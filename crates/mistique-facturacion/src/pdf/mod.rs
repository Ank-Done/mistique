//! PDF helpers for invoices (`pdf_invoice.py`) and certificates (`certificate.py`), on
//! printpdf 0.7 (kept over krilla: already in the dependency set, pure Rust, enough for
//! these two fixed layouts).
//!
//! The API mirrors reportlab's canvas so layouts port line by line: coordinates and sizes in
//! **points from the bottom-left corner**, `text` = `drawString`, `text_right` =
//! `drawRightString`, `text_center` = `drawCentredString`, `string_width` =
//! `pdfmetrics.stringWidth` (exact reportlab widths for the standard fonts, see [`afm`]).
//!
//! Fonts: the PDF standard fonts (WinAnsi/cp1252 text) and Noto Sans JP from
//! `WEB_DIR/fonts` for text that cp1252 cannot encode ([`pick_font`] = `certificate._pick`).
//!
//! printpdf documents are not `Send`: build PDFs inside `tokio::task::spawn_blocking`.

pub mod afm;
pub mod invoice;

pub use invoice::{InvoiceDoc, invoice_pdf, pdf_money};

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use printpdf::path::{PaintMode, WindingOrder};
use printpdf::{
    BuiltinFont, Color as PColor, ColorBits, ColorSpace, Image, ImageTransform, ImageXObject,
    IndirectFontRef, Line, Mm, PdfDocument, PdfDocumentReference, PdfLayerIndex, PdfLayerReference,
    PdfPageIndex, Point, Polygon, Pt, Px, Rgb,
};

/// Letter size in points (reportlab `letter`).
pub const LETTER: (f32, f32) = (612.0, 792.0);
/// Landscape letter.
pub const LETTER_LANDSCAPE: (f32, f32) = (792.0, 612.0);
/// Millimetres → points (reportlab `mm`).
pub const MM: f32 = 72.0 / 25.4;

/// The fonts available to layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Helvetica,
    HelveticaBold,
    Courier,
    CourierBold,
    /// Noto Sans JP Regular (subset), for kana/kanji and any non-cp1252 text.
    NotoSansJp,
}

/// RGB color 0..1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color(pub f32, pub f32, pub f32);

impl Color {
    pub const BLACK: Color = Color(0.0, 0.0, 0.0);
    pub const WHITE: Color = Color(1.0, 1.0, 1.0);

    /// `#RRGGBB` (invalid → black), like `HexColor`.
    pub fn hex(s: &str) -> Color {
        let h = s.trim_start_matches('#');
        let p = |i: usize| {
            h.get(i..i + 2)
                .and_then(|x| u8::from_str_radix(x, 16).ok())
                .unwrap_or(0) as f32
                / 255.0
        };
        if h.len() == 6 {
            Color(p(0), p(2), p(4))
        } else {
            Color::BLACK
        }
    }

    fn pdf(self) -> PColor {
        PColor::Rgb(Rgb::new(self.0, self.1, self.2, None))
    }
}

/// Identidad visual del recibo.
pub mod palette {
    // Identidad Mistique: negro abismo, azul profundo, carmesí y blanco.
    use super::Color;
    /// Negro abismo (bandas de encabezado y texto principal sobre claro).
    pub fn dark() -> Color {
        Color::hex("#070A16")
    }
    /// Panel azul noche (banda del total).
    pub fn panel() -> Color {
        Color::hex("#121A36")
    }
    /// Azul de marca (antes cian). 4.8:1 sobre `light()`, 3.8:1 sobre `dark()` en texto grande.
    pub fn cyan() -> Color {
        Color::hex("#2F5BFF")
    }
    /// Carmesí de marca: filetes y detalles; nunca significa error.
    pub fn crimson() -> Color {
        Color::hex("#D4163C")
    }
    /// Carmesí claro para texto sobre `dark()` (≈7:1).
    pub fn crimson_light() -> Color {
        Color::hex("#FF6B81")
    }
    pub fn green() -> Color {
        Color::hex("#13784A")
    }
    pub fn amber() -> Color {
        Color::hex("#F5B43C")
    }
    pub fn light() -> Color {
        Color::hex("#F5F7FF")
    }
    pub fn grey() -> Color {
        Color::hex("#545D7A")
    }
    pub fn line() -> Color {
        Color::hex("#D5DAEA")
    }
}

/// cp1252 byte of a character (`None` when the standard fonts cannot draw it).
pub fn cp1252_byte(ch: char) -> Option<u8> {
    let c = ch as u32;
    if c < 0x80 || (0xA0..=0xFF).contains(&c) {
        return Some(c as u8);
    }
    const HIGH: [(u32, u8); 27] = [
        (0x20AC, 0x80),
        (0x201A, 0x82),
        (0x0192, 0x83),
        (0x201E, 0x84),
        (0x2026, 0x85),
        (0x2020, 0x86),
        (0x2021, 0x87),
        (0x02C6, 0x88),
        (0x2030, 0x89),
        (0x0160, 0x8A),
        (0x2039, 0x8B),
        (0x0152, 0x8C),
        (0x017D, 0x8E),
        (0x2018, 0x91),
        (0x2019, 0x92),
        (0x201C, 0x93),
        (0x201D, 0x94),
        (0x2022, 0x95),
        (0x2013, 0x96),
        (0x2014, 0x97),
        (0x02DC, 0x98),
        (0x2122, 0x99),
        (0x0161, 0x9A),
        (0x203A, 0x9B),
        (0x0153, 0x9C),
        (0x017E, 0x9E),
        (0x0178, 0x9F),
    ];
    HIGH.iter().find(|(u, _)| *u == c).map(|(_, b)| *b)
}

/// `certificate._latin(text)`: every character is drawable with the standard fonts.
pub fn is_cp1252(text: &str) -> bool {
    text.chars().all(|c| cp1252_byte(c).is_some())
}

/// `certificate._pick(text, latin_font)`: the latin font, or Noto Sans JP when needed.
pub fn pick_font(text: &str, latin: Font) -> Font {
    if is_cp1252(text) {
        latin
    } else {
        Font::NotoSansJp
    }
}

/// Every character of `text` has a glyph in the TrueType font `data` (reportlab
/// `all(ord(ch) in face.charToGlyph for ch in text)`); `false` when the font cannot be read.
pub fn ttf_has_glyphs(data: &[u8], text: &str) -> bool {
    let Ok(face) = ttf_parser::Face::parse(data, 0) else {
        return false;
    };
    text.chars().all(|c| face.glyph_index(c).is_some())
}

/// The glyph-aware `certificate._pick(text, latin_font)`: `latin` for non-empty cp1252 text,
/// else Noto Sans JP when the loaded font has every glyph, else `None` (leave the text out:
/// a font without the glyph would print empty boxes).
pub fn pick_font_checked(text: &str, latin: Font, assets: &PdfAssets) -> Option<Font> {
    if !text.is_empty() && is_cp1252(text) {
        return Some(latin);
    }
    match &assets.noto_jp {
        Some(data) if ttf_has_glyphs(data, text) => Some(Font::NotoSansJp),
        _ => None,
    }
}

/// Files shared by all PDFs, read once at startup from `WEB_DIR`.
#[derive(Debug, Clone, Default)]
pub struct PdfAssets {
    /// `fonts/NotoSansJP-Regular-subset.ttf`.
    pub noto_jp: Option<Arc<Vec<u8>>>,
    /// `static/logo.png` (certificate/invoice logo).
    pub logo_black: Option<Arc<Vec<u8>>>,
}

impl PdfAssets {
    pub fn load(web_dir: &Path) -> PdfAssets {
        let read = |p: &Path| std::fs::read(p).ok().map(Arc::new);
        PdfAssets {
            noto_jp: read(&web_dir.join("fonts/NotoSansJP-Regular-subset.ttf")),
            logo_black: read(&web_dir.join("static/logo.png")),
        }
    }
}

fn mm(pt: f32) -> Mm {
    Mm::from(Pt(pt))
}

/// A PDF being drawn (reportlab-like canvas).
pub struct Pdf {
    doc: PdfDocumentReference,
    page: PdfPageIndex,
    layer: PdfLayerIndex,
    size: (f32, f32),
    fonts: HashMap<Font, IndirectFontRef>,
    jp_data: Option<Arc<Vec<u8>>>,
}

impl Pdf {
    /// New document with one page of `size` points.
    pub fn new(title: &str, size: (f32, f32), assets: &PdfAssets) -> anyhow::Result<Pdf> {
        let (doc, page, layer) = PdfDocument::new(title, mm(size.0), mm(size.1), "main");
        let mut fonts = HashMap::new();
        for (f, b) in [
            (Font::Helvetica, BuiltinFont::Helvetica),
            (Font::HelveticaBold, BuiltinFont::HelveticaBold),
            (Font::Courier, BuiltinFont::Courier),
            (Font::CourierBold, BuiltinFont::CourierBold),
        ] {
            fonts.insert(
                f,
                doc.add_builtin_font(b)
                    .map_err(|e| anyhow::anyhow!("pdf font: {e}"))?,
            );
        }
        if let Some(data) = &assets.noto_jp {
            let font = doc
                .add_external_font(Cursor::new(data.as_slice()))
                .map_err(|e| anyhow::anyhow!("pdf jp font: {e}"))?;
            fonts.insert(Font::NotoSansJp, font);
        }
        Ok(Pdf {
            doc,
            page,
            layer,
            size,
            fonts,
            jp_data: assets.noto_jp.clone(),
        })
    }

    /// Page size in points.
    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    /// `showPage()`: continues on a new page of the same size.
    pub fn new_page(&mut self) {
        let (page, layer) = self.doc.add_page(mm(self.size.0), mm(self.size.1), "main");
        self.page = page;
        self.layer = layer;
    }

    fn layer(&self) -> PdfLayerReference {
        self.doc.get_page(self.page).get_layer(self.layer)
    }

    fn font(&self, f: Font) -> Option<&IndirectFontRef> {
        self.fonts
            .get(&f)
            .or_else(|| self.fonts.get(&Font::Helvetica))
    }

    /// `pdfmetrics.stringWidth(text, font, size)` in points.
    pub fn string_width(&self, text: &str, font: Font, size: f32) -> f32 {
        string_width(text, font, size, self.jp_data.as_deref().map(Vec::as_slice))
    }

    /// `certificate._fit`: the largest size ≤ `size` (step 0.5) whose width fits
    /// `max_width`, but not below `min_size`.
    pub fn fit_size(
        &self,
        text: &str,
        font: Font,
        max_width: f32,
        size: f32,
        min_size: f32,
    ) -> f32 {
        let mut s = size;
        while s > min_size && self.string_width(text, font, s) > max_width {
            s -= 0.5;
        }
        s.max(min_size)
    }

    /// `_fit(c, text, font, size, max_width, min_size)` of certificate.py: steps of `step`
    /// points (1.0 there) while wider than `max_width` and above `min_size`; the result is
    /// **not** clamped (a last step may go below `min_size`, as in Python).
    pub fn fit_size_step(
        &self,
        text: &str,
        font: Font,
        max_width: f32,
        size: f32,
        min_size: f32,
        step: f32,
    ) -> f32 {
        let step = if step > 0.0 { step } else { 1.0 };
        let mut s = size;
        while s > min_size && self.string_width(text, font, s) > max_width {
            s -= step;
        }
        s
    }

    /// `canvas.setAuthor(author)`: the document's Author metadata.
    pub fn with_author(self, author: &str) -> Pdf {
        let Pdf {
            doc,
            page,
            layer,
            size,
            fonts,
            jp_data,
        } = self;
        Pdf {
            doc: doc.with_author(author),
            page,
            layer,
            size,
            fonts,
            jp_data,
        }
    }

    /// `drawString(x, y, text)`.
    pub fn text(&self, x: f32, y: f32, text: &str, font: Font, size: f32, color: Color) {
        let Some(f) = self.font(font) else { return };
        let font = if font == Font::NotoSansJp && !self.fonts.contains_key(&Font::NotoSansJp) {
            Font::Helvetica
        } else {
            font
        };
        let layer = self.layer();
        layer.set_fill_color(color.pdf());
        let drawable: String = if font == Font::NotoSansJp {
            text.to_string()
        } else {
            text.chars()
                .map(|c| if cp1252_byte(c).is_some() { c } else { '?' })
                .collect()
        };
        layer.use_text(drawable, size, mm(x), mm(y), f);
    }

    /// `drawRightString(x, y, text)`.
    pub fn text_right(&self, x: f32, y: f32, text: &str, font: Font, size: f32, color: Color) {
        let w = self.string_width(text, font, size);
        self.text(x - w, y, text, font, size, color);
    }

    /// `drawCentredString(x, y, text)`.
    pub fn text_center(&self, x: f32, y: f32, text: &str, font: Font, size: f32, color: Color) {
        let w = self.string_width(text, font, size);
        self.text(x - w / 2.0, y, text, font, size, color);
    }

    fn paint(
        &self,
        rings: Vec<Vec<(Point, bool)>>,
        fill: Option<Color>,
        stroke: Option<(Color, f32)>,
    ) {
        let layer = self.layer();
        let mode = match (fill, stroke) {
            (Some(_), Some(_)) => PaintMode::FillStroke,
            (Some(_), None) => PaintMode::Fill,
            (None, Some(_)) => PaintMode::Stroke,
            (None, None) => return,
        };
        if let Some(c) = fill {
            layer.set_fill_color(c.pdf());
        }
        if let Some((c, w)) = stroke {
            layer.set_outline_color(c.pdf());
            layer.set_outline_thickness(w);
        }
        layer.add_polygon(Polygon {
            rings,
            mode,
            winding_order: WindingOrder::NonZero,
        });
    }

    /// `rect(x, y, w, h, fill, stroke)`.
    pub fn rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        fill: Option<Color>,
        stroke: Option<(Color, f32)>,
    ) {
        let pts = vec![
            (Point::new(mm(x), mm(y)), false),
            (Point::new(mm(x + w), mm(y)), false),
            (Point::new(mm(x + w), mm(y + h)), false),
            (Point::new(mm(x), mm(y + h)), false),
        ];
        self.paint(vec![pts], fill, stroke);
    }

    /// `roundRect(x, y, w, h, r, fill, stroke)` (cubic Bézier corners). In printpdf a curve
    /// is `start(true), control1(true), control2, end`.
    #[allow(clippy::too_many_arguments)]
    pub fn round_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        fill: Option<Color>,
        stroke: Option<(Color, f32)>,
    ) {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        let k = 0.552_284_8 * r;
        let p = |px: f32, py: f32, handle: bool| (Point::new(mm(px), mm(py)), handle);
        let pts = vec![
            p(x + r, y, false),
            p(x + w - r, y, true),
            p(x + w - r + k, y, true),
            p(x + w, y + r - k, false),
            p(x + w, y + r, false),
            p(x + w, y + h - r, true),
            p(x + w, y + h - r + k, true),
            p(x + w - r + k, y + h, false),
            p(x + w - r, y + h, false),
            p(x + r, y + h, true),
            p(x + r - k, y + h, true),
            p(x, y + h - r + k, false),
            p(x, y + h - r, false),
            p(x, y + r, true),
            p(x, y + r - k, true),
            p(x + r - k, y, false),
            p(x + r, y, false),
        ];
        self.paint(vec![pts], fill, stroke);
    }

    /// `circle(cx, cy, r, fill, stroke)`.
    pub fn circle(
        &self,
        cx: f32,
        cy: f32,
        r: f32,
        fill: Option<Color>,
        stroke: Option<(Color, f32)>,
    ) {
        self.round_rect(cx - r, cy - r, 2.0 * r, 2.0 * r, r, fill, stroke);
    }

    /// `line(x1, y1, x2, y2)` with a color and width.
    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, color: Color, width: f32) {
        let layer = self.layer();
        layer.set_outline_color(color.pdf());
        layer.set_outline_thickness(width);
        layer.add_line(Line {
            points: vec![
                (Point::new(mm(x1), mm(y1)), false),
                (Point::new(mm(x2), mm(y2)), false),
            ],
            is_closed: false,
        });
    }

    /// `drawImage(png, x, y, w, h)`: a PNG/JPEG composited over white, scaled to w × h points.
    pub fn image(&self, data: &[u8], x: f32, y: f32, w: f32, h: f32) -> anyhow::Result<()> {
        let img = image::load_from_memory(data)?.to_rgba8();
        let (pw, ph) = img.dimensions();
        let mut rgb = Vec::with_capacity((pw * ph * 3) as usize);
        for px in img.pixels() {
            let a = f32::from(px[3]) / 255.0;
            for c in 0..3 {
                rgb.push((f32::from(px[c]) * a + 255.0 * (1.0 - a)).round() as u8);
            }
        }
        let xobj = ImageXObject {
            width: Px(pw as usize),
            height: Px(ph as usize),
            color_space: ColorSpace::Rgb,
            bits_per_component: ColorBits::Bit8,
            interpolate: true,
            image_data: rgb,
            image_filter: None,
            smask: None,
            clipping_bbox: None,
        };
        // At 72 dpi one pixel is one point; scale to the requested box.
        Image::from(xobj).add_to_layer(
            self.layer(),
            ImageTransform {
                translate_x: Some(mm(x)),
                translate_y: Some(mm(y)),
                scale_x: Some(w / pw as f32),
                scale_y: Some(h / ph as f32),
                dpi: Some(72.0),
                ..Default::default()
            },
        );
        Ok(())
    }

    /// The finished PDF bytes.
    pub fn finish(self) -> anyhow::Result<Vec<u8>> {
        self.doc
            .save_to_bytes()
            .map_err(|e| anyhow::anyhow!("pdf save: {e}"))
    }
}

/// `stringWidth` without a document (standard fonts; `jp` = Noto Sans JP font data).
pub fn string_width(text: &str, font: Font, size: f32, jp: Option<&[u8]>) -> f32 {
    let table = match font {
        Font::Helvetica => &afm::HELVETICA,
        Font::HelveticaBold => &afm::HELVETICA_BOLD,
        Font::Courier => &afm::COURIER,
        Font::CourierBold => &afm::COURIER_BOLD,
        Font::NotoSansJp => {
            let Some(face) = jp.and_then(|d| ttf_parser::Face::parse(d, 0).ok()) else {
                return string_width(text, Font::Helvetica, size, None);
            };
            let upem = f32::from(face.units_per_em().max(1));
            let units: f32 = text
                .chars()
                .map(|c| {
                    face.glyph_index(c)
                        .and_then(|g| face.glyph_hor_advance(g))
                        .map(f32::from)
                        .unwrap_or(upem / 2.0)
                })
                .sum();
            return units * size / upem;
        }
    };
    let units: u32 = text
        .chars()
        .map(|c| {
            cp1252_byte(c)
                .map(|b| u32::from(table[b as usize]))
                .unwrap_or(0)
        })
        .sum();
    units as f32 * size / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_match_reportlab() {
        // pdfmetrics.stringWidth("Ankin Cloud Academy", "Helvetica", 10) == 98.37 (tests/data)
        assert!(
            (string_width("Ankin Cloud Academy", Font::Helvetica, 10.0, None) - 98.37).abs() < 0.01
        );
        assert_eq!(string_width("abc", Font::Courier, 10.0, None), 18.0);
        assert!(is_cp1252("Certificado — €"));
        assert!(!is_cp1252("証明書"));
        assert_eq!(pick_font("証明書", Font::Helvetica), Font::NotoSansJp);
        assert_eq!(
            Color::hex("#38BDF8"),
            Color(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0)
        );
    }

    #[test]
    fn draws_a_document() {
        let assets = PdfAssets::default();
        let mut pdf = Pdf::new("t", LETTER, &assets).expect("pdf");
        pdf.rect(18.0 * MM, 700.0, 200.0, 40.0, Some(palette::dark()), None);
        pdf.round_rect(
            50.0,
            50.0,
            100.0,
            60.0,
            8.0,
            None,
            Some((palette::line(), 1.0)),
        );
        pdf.text_center(
            306.0,
            720.0,
            "Factura ñ €",
            Font::HelveticaBold,
            14.0,
            Color::WHITE,
        );
        pdf.line(18.0, 100.0, 594.0, 100.0, palette::grey(), 0.5);
        pdf.new_page();
        pdf.text(10.0, 10.0, "日本", Font::NotoSansJp, 12.0, Color::BLACK); // no JP font → falls back
        let bytes = pdf.finish().expect("bytes");
        assert!(bytes.starts_with(b"%PDF"));
    }

    #[test]
    fn fit_steps_author_and_glyph_checks() {
        let pdf = Pdf::new("t", LETTER, &PdfAssets::default()).expect("pdf");
        let text = "Nombre muy largo de una persona para el certificado";
        let half = pdf.fit_size(text, Font::HelveticaBold, 200.0, 38.0, 11.0);
        let one = pdf.fit_size_step(text, Font::HelveticaBold, 200.0, 38.0, 11.0, 1.0);
        assert!(pdf.string_width(text, Font::HelveticaBold, one) <= 200.0 || one <= 11.0);
        assert!(one <= half + 1.0 && one.fract() == 0.0);
        assert_eq!(
            pdf.fit_size_step("x", Font::Helvetica, 200.0, 38.0, 11.0, 1.0),
            38.0
        );
        let bytes = pdf
            .with_author("Mistique")
            .finish()
            .expect("bytes");
        assert!(bytes.starts_with(b"%PDF"));
        assert!(!ttf_has_glyphs(b"not a font", "a"));
        let none = PdfAssets::default();
        assert_eq!(
            pick_font_checked("Ana López", Font::Helvetica, &none),
            Some(Font::Helvetica)
        );
        assert_eq!(pick_font_checked("山田", Font::Helvetica, &none), None);
        assert_eq!(pick_font_checked("", Font::Helvetica, &none), None);
    }
}
