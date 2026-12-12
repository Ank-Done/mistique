# Narrador de Mistique: todo en CPU (la RX 6600 no tiene CUDA). Dos etapas que comparten capas:
#   docker build --target analisis -t mistique-voz:analisis .   (~0.7 GB)
#   docker build --target xtts     -t mistique-voz:xtts .       (~3 GB en total, reusa la anterior)
# El código NO se copia a la imagen: run.sh monta esta carpeta en /app (editar no obliga a reconstruir).
# Los modelos se descargan al volumen /modelos (named volume `mistique_voz_modelos`), no a la imagen.

FROM python:3.11-slim AS analisis
ENV PIP_NO_CACHE_DIR=1 \
    PIP_DISABLE_PIP_VERSION_CHECK=1 \
    PYTHONDONTWRITEBYTECODE=1 \
    PYTHONUNBUFFERED=1 \
    HF_HOME=/modelos/hf \
    XDG_CACHE_HOME=/modelos/cache \
    XDG_DATA_HOME=/modelos/data \
    TTS_HOME=/modelos/tts
RUN apt-get update \
 && apt-get install -y --no-install-recommends libsndfile1 \
 && rm -rf /var/lib/apt/lists/*
COPY requirements-analisis.txt /tmp/
RUN pip install -r /tmp/requirements-analisis.txt
WORKDIR /app

FROM analisis AS xtts
COPY requirements-xtts.txt /tmp/
# El índice CPU de PyTorch va como extra: sus ruedas «+cpu» ganan a las de PyPI (CUDA).
RUN pip install --extra-index-url https://download.pytorch.org/whl/cpu -r /tmp/requirements-xtts.txt \
 && python -c "import torch, sys; sys.exit('se instaló torch con CUDA (pesa de más)') if torch.version.cuda else print('torch', torch.__version__, 'CPU ✓')"

# Etapa «vc» (= xtts + ~0.3 GB): voz base con acento MEXICANO (Piper es_MX) + conversión de timbre a tu
# voz (OpenVoice V2 ToneColorConverter, MIT; alternativa kNN-VC, MIT). Ver convertir_voz.py.
#   docker build --target vc -t mistique-voz:vc .
FROM xtts AS vc
ENV TORCH_HOME=/modelos/torch
COPY requirements-vc.txt /tmp/
RUN pip install --extra-index-url https://download.pytorch.org/whl/cpu -r /tmp/requirements-vc.txt \
 && pip install --no-deps "https://github.com/myshell-ai/OpenVoice/archive/74a1d147b17a8c3092dd5430504bd83ef6c7eb23.zip" \
 && python -c "import torch, sys; sys.exit('torch con CUDA') if torch.version.cuda else print('torch', torch.__version__, 'CPU ✓')" \
 && python -c "from openvoice.models import SynthesizerTrn; from openvoice.mel_processing import spectrogram_torch; import piper_tts; print('openvoice + piper ✓')"
