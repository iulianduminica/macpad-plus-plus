import os
from PIL import Image

d = os.path.join(os.path.dirname(os.path.abspath(__file__)), "artwork")
im = Image.open(os.path.join(d, "logo.png")).convert("RGBA")
w, h = im.size
raw = im.tobytes()
open(os.path.join(d, "logo.rgba"), "wb").write(raw)
print("logo.rgba %dx%d %d bytes" % (w, h, len(raw)))
