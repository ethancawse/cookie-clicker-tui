# Optional visual regression helper. Only the Node application is needed to play.
from PIL import Image, ImageDraw, ImageFont
import base64, json, os, sys
from pathlib import Path

s = json.loads(sys.stdin.buffer.read().decode('utf-8'))
w, h = s['width'], s['height']
cw, ch = s.get('cw', 10), s.get('ch', 20)
canvas = Image.new('RGB', (cw*w, ch*h))
draw = ImageDraw.Draw(canvas)
fonts = [ImageFont.truetype(str(Path(os.environ.get('WINDIR', 'C:/Windows'), 'Fonts', 'consola'+suffix+'.ttf')), round(min(cw*1.75,ch*0.85)))
         for suffix in ['', 'b', 'i', 'z']]
def rgb(c):
    return ((c >> 16) & 255, (c >> 8) & 255, c & 255)

if s['colors']:
    raw = base64.b64decode(s['colors'])
    atlas = Image.frombytes('RGB', (cw, ch*w*h), raw, 'raw', 'BGRX')
for i, glyph in enumerate(s['chars']):
    x, y = (i % w)*cw, (i // w)*ch
    if s['mask'] and s['mask'][i]:
        canvas.paste(atlas.crop((0, ch*i, cw, ch*(i+1))), (x,y))
        continue
    fg, bg = rgb(s['fg'][i]), rgb(s['bg'][i])
    attr = s['attr'][i]
    draw.rectangle((x,y,x+cw-1,y+ch-1), bg)
    if glyph in ('\u2580','\u2584','\u2588'):
        draw.rectangle((x, y+(ch//2 if glyph == '\u2584' else 0), x+cw-1, y+(ch//2 if glyph == '\u2580' else ch)-1), fg)
    elif glyph and glyph != ' ':
        draw.text((x,y), glyph, font=fonts[(attr&1)+((attr&4)>>1)], fill=fg)
out = Path(__file__).resolve().parent.parent / 'previews'
out.mkdir(exist_ok=True)
canvas.save(out/(s['name']+'.png'))
# Same bakery, tick and viewport. Show the left panel at native pixel size.
if s['name'] == 'blocks' and s.get('compare'):
    panel = int(w * 0.30) * 10
    comparison = Image.new('RGB', (panel*2+12, 20*h+40), (10, 17, 32))
    legend = ImageDraw.Draw(comparison)
    with Image.open(out/'steam.png') as high:
        for x, frame, label in [(0, high, 'High  /  Sixel'), (panel+12, canvas, 'Low  /  TrueColor blocks')]:
            comparison.paste(frame.crop((0, 0, panel, 20*h)), (x, 40))
            legend.text((x+12, 10), label, font=fonts[1], fill=(255, 224, 159))
    comparison.save(out/'comparison.png')
canvas.thumbnail((960,600))
canvas.save(out/(s['name']+'-small.png'))
