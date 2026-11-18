#!/usr/bin/env bash
# Motor GPU del separador de pistas de QUANTUM (placas NVIDIA): un entorno de Python propio con
# PyTorch para CUDA 12.6 (sirve desde las GTX 10xx) y Demucs (MIT), con el modelo htdemucs de 6
# pistas. Descarga unos 2,5 GB la primera vez. Si no hay placa NVIDIA, igual funciona (más lento).
set -euo pipefail
DIR="${XDG_DATA_HOME:-$HOME/.local/share}/quantum-daw/ia"
mkdir -p "$DIR"
cd "$DIR"
rm -f gpu/.listo
echo "Creando el entorno de Python…"
python3 -m venv gpu
. gpu/bin/activate
python -m pip install --upgrade pip
echo "Descargando PyTorch con CUDA (lo más grande, unos 2,5 GB)…"
pip install torch --index-url https://download.pytorch.org/whl/cu126
echo "Instalando Demucs…"
pip install numpy einops julius pyyaml tqdm omegaconf retrying submitit treetable
# Sin dependencias: Demucs pide versiones viejas de torchaudio que no hacen falta para separar.
pip install --no-deps demucs openunmix dora-search
echo "Descargando el modelo de 6 pistas…"
python - <<'PY'
import torch
from demucs.pretrained import get_model
get_model("htdemucs_6s")
print("GPU:", torch.cuda.get_device_name(0) if torch.cuda.is_available() else "no hay (se usará el procesador)")
PY
touch gpu/.listo
echo "Motor GPU del separador listo"
