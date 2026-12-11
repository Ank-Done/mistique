FROM alpine:latest
# ttf-dejavu + fontconfig: libass necesita una fuente para quemar los subtítulos.
RUN apk add --no-cache ffmpeg ttf-dejavu fontconfig && fc-cache -f
ENTRYPOINT ["ffmpeg"]
