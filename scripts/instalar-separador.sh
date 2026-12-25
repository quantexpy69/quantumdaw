#!/usr/bin/env bash
# Separador de pistas de QUANTUM: compila demucs.cpp (MIT, https://github.com/sevagh/demucs.cpp)
# y descarga el modelo htdemucs de 6 pistas (voz, batería, bajo, guitarra, piano y otros; MIT).
# Funciona sin internet una vez instalado, en el procesador (sin placa de video).
# Necesita: git, cmake y g++. Ocupa unos 60 MB de modelo y unos minutos de compilación.
set -euo pipefail
DIR="${XDG_DATA_HOME:-$HOME/.local/share}/quantum-daw/ia"
mkdir -p "$DIR/modelos"
cd "$DIR"
if [ ! -d demucs.cpp ]; then
    git clone --depth 1 --recurse-submodules --shallow-submodules https://github.com/sevagh/demucs.cpp
fi
cd demucs.cpp
mkdir -p build
cd build
# Sin OpenBLAS (no hace falta instalar nada del sistema); con él es algo más rápido.
# CMake 4 ya no acepta proyectos que piden < 3.5 (las librerías incluidas lo hacen): se permite igual.
rm -f CMakeCache.txt
cmake .. -DUSE_OPENBLAS=OFF -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5
make -j"$(nproc)" demucs_mt.cpp.main
cd "$DIR/modelos"
if [ ! -s ggml-model-htdemucs-6s-f16.bin ]; then
    curl -L --fail -o ggml-model-htdemucs-6s-f16.bin.part \
        "https://huggingface.co/datasets/Retrobear/demucs.cpp/resolve/main/ggml-model-htdemucs-6s-f16.bin?download=true"
    mv ggml-model-htdemucs-6s-f16.bin.part ggml-model-htdemucs-6s-f16.bin
fi
echo "Separador de pistas listo en $DIR"
