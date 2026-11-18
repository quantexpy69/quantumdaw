# Separador de pistas de QUANTUM con la GPU (Demucs htdemucs_6s, MIT). Lee audio estéreo float32
# intercalado a 44,1 kHz y escribe una fuente por archivo (mismo formato) en la carpeta de salida.
# Avance en la salida estándar: «AVANCE 45».
import sys
import numpy as np
import torch
from demucs.pretrained import get_model
from demucs.apply import apply_model

entrada, salida = sys.argv[1], sys.argv[2]
x = np.fromfile(entrada, dtype=np.float32).reshape(-1, 2).T.copy()
dispositivo = "cuda" if torch.cuda.is_available() else "cpu"
print("MOTOR", torch.cuda.get_device_name(0) if dispositivo == "cuda" else "procesador", flush=True)
modelo = get_model("htdemucs_6s")
modelo.to(dispositivo)
modelo.eval()
wav = torch.from_numpy(x)
ref = wav.mean(0)
media, desvio = ref.mean(), ref.std() + 1e-8
wav = (wav - media) / desvio
# De a trozos (para mostrar el avance y no llenar la memoria de la placa).
trozo = 44100 * 30
n = wav.shape[1]
partes = []
with torch.no_grad():
    for k, a in enumerate(range(0, n, trozo)):
        # Con un poco de solapamiento para que no se noten las uniones.
        ia, ib = max(0, a - 44100), min(n, a + trozo + 44100)
        y = apply_model(modelo, wav[None, :, ia:ib].to(dispositivo), device=dispositivo, split=True, overlap=0.25, progress=False)[0]
        partes.append(y[:, :, a - ia : a - ia + min(trozo, n - a)].cpu())
        print("AVANCE", int(min(100, (a + trozo) * 100 / n)), flush=True)
fuentes = torch.cat(partes, dim=2) * desvio + media
for nombre, s in zip(modelo.sources, fuentes):
    s.numpy().T.astype(np.float32).tofile(f"{salida}/{nombre}.f32")
print("LISTO", flush=True)
