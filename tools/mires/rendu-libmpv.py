# Rend un graphe lavfi via libmpv : images PNG (vo=image) et son WAV (ao=pcm).
import ctypes, sys, os, time
import os as _os
# Usage : python3 rendu-libmpv.py "<graphe lavfi>" <dossier de sortie> <durée en s>
# MPV_LIB : chemin de la libmpv (par défaut celle de /Applications/MediaStar.app).
lib = ctypes.CDLL(_os.environ.get("MPV_LIB", "/Applications/MediaStar.app/Contents/Frameworks/libmpv.2.dylib"))
lib.mpv_create.restype = ctypes.c_void_p
lib.mpv_wait_event.restype = ctypes.c_void_p
lib.mpv_wait_event.argtypes = [ctypes.c_void_p, ctypes.c_double]
lib.mpv_set_option_string.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
lib.mpv_initialize.argtypes = [ctypes.c_void_p]
lib.mpv_command.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_char_p)]
graph, outdir, secs = sys.argv[1], sys.argv[2], sys.argv[3]
os.makedirs(outdir, exist_ok=True)
h = lib.mpv_create()
for k, v in [("vo","image"),("vo-image-format","png"),("vo-image-outdir",outdir),("ao","pcm"),
             ("ao-pcm-file",outdir+"/son.wav"),("end",secs),("terminal","yes"),("msg-level","all=warn"),
             ("untimed","yes"),("video-sync","audio"),("hwdec","no")]:
    lib.mpv_set_option_string(h, k.encode(), v.encode())
lib.mpv_initialize(h)
args = (ctypes.c_char_p*4)(b"loadfile", ("av://lavfi:"+graph).encode(), b"replace", None)
t0=time.time(); lib.mpv_command(h, args)
class Ev(ctypes.Structure): _fields_=[("id",ctypes.c_int),("err",ctypes.c_int),("ud",ctypes.c_uint64),("data",ctypes.c_void_p)]
while True:
    e = Ev.from_address(lib.mpv_wait_event(h, 30))
    if e.id in (7, 1): # END_FILE, SHUTDOWN
        break
print("durée de rendu", round(time.time()-t0,2), "s ;", len([f for f in os.listdir(outdir) if f.endswith(".png")]), "images")
