"""Draws the disk image's window background (decision 018): the app's dark background
with its two faint glows, a curved amber arrow from Duckly to Applications, and a line of
help.

    python3 packaging/macos/make-background.py

Writes background.png (520 x 320) and background@2x.png next to this file. Needs Pillow;
the text is in Fira Sans (set FIRA to the folder with FiraSans-Regular.ttf and
-Medium.ttf). The icon positions here must
match scripts/dmg-macos.sh: centres at x 130 and 390, y 140.
"""
import os
from PIL import Image, ImageDraw, ImageFilter, ImageFont
W,H=520,320
def make(scale):
    w,h=W*scale,H*scale
    img=Image.new("RGB",(w,h),(0x10,0x0e,0x0c))
    # soft glows like the app's background: warm top left, cool bottom right
    for (cx,cy,r,col,a) in [(0.05,0.0,0.75,(0xee,0xb1,0x54),26),(1.0,1.05,0.7,(0x5a,0x6b,0xd8),22)]:
        g=Image.new("L",(w//4,h//4),0); d=ImageDraw.Draw(g)
        R=r*w/4*0.8; x=cx*w/4; y=cy*h/4
        d.ellipse((x-R,y-R,x+R,y+R),fill=a)
        g=g.filter(ImageFilter.GaussianBlur(w/16)).resize((w,h),Image.BILINEAR)
        img=Image.composite(Image.new("RGB",(w,h),col),img,g)
    # A curved arrow over the gap between the icons (centres x 130 and 390, y 140),
    # thin at its start and fuller at its head, with an open, rounded head.
    import math
    k=4*scale; big=Image.new("RGBA",(W*k,H*k),(0,0,0,0)); d=ImageDraw.Draw(big)
    amber=(0xee,0xb1,0x54,240)
    p=[(210,150),(236,108),(286,106),(310,138)]
    def at(t):
        u=1-t
        return (u**3*p[0][0]+3*u*u*t*p[1][0]+3*u*t*t*p[2][0]+t**3*p[3][0],
                u**3*p[0][1]+3*u*u*t*p[1][1]+3*u*t*t*p[2][1]+t**3*p[3][1])
    def dot(x,y,r):
        d.ellipse(((x-r)*k,(y-r)*k,(x+r)*k,(y+r)*k),fill=amber)
    n=400
    for i in range(n+1):
        t=i/n; x,y=at(t)
        dot(x,y,0.7+1.2*t)
    # the head: two strokes back from the tip, along the curve's last direction
    tx,ty=at(1.0); bx,by=at(0.97)
    ang=math.atan2(ty-by,tx-bx)
    for side in (-1,1):
        a2=ang+math.pi+side*math.radians(40)
        for i in range(121):
            f=i/120*15
            dot(tx+math.cos(a2)*f,ty+math.sin(a2)*f,1.9)
    big=big.resize((w,h),Image.LANCZOS)
    img.paste(big,(0,0),big)
    # Finder draws the icons' names in black over a background picture, whatever the
    # theme, so each name sits on a light pill (Finder's text at 13 px, centred under
    # the icon, about y 214).
    k2=4*scale; pills=Image.new("RGBA",(W*k2,H*k2),(0,0,0,0)); pd=ImageDraw.Draw(pills)
    for cx,width in ((130,74),(390,112)):
        pd.rounded_rectangle(((cx-width/2)*k2,203*k2,(cx+width/2)*k2,225*k2),radius=11*k2,
                             fill=(0xec,0xe7,0xdf,236))
    pills=pills.resize((w,h),Image.LANCZOS)
    img.paste(pills,(0,0),pills)
    # The help line, the two places a little brighter.
    d=ImageDraw.Draw(img)
    # Fira Sans: humanist and round, like Ubuntu (SIL OFL; only drawn into the picture).
    fonts=os.environ.get("FIRA","/usr/share/fonts/truetype/google-fonts/ofl/firasans")
    regular=ImageFont.truetype(os.path.join(fonts,"FiraSans-Regular.ttf"),14*scale)
    strong=ImageFont.truetype(os.path.join(fonts,"FiraSans-Medium.ttf"),14*scale)
    muted=(0x89,0x85,0x81); soft=(0xd9,0xd4,0xcc)
    parts=[("Drag ",regular,muted),("Duckly",strong,soft),(" to ",regular,muted),
           ("Applications",strong,soft),(" to install",regular,muted)]
    total=sum(d.textlength(t,font=f) for t,f,_ in parts)
    x=(w-total)/2
    for t,f,c in parts:
        d.text((x,268*scale),t,font=f,fill=c)
        x+=d.textlength(t,font=f)
    return img
here = os.path.dirname(os.path.abspath(__file__))
make(1).save(os.path.join(here, "background.png"))
make(2).save(os.path.join(here, "background@2x.png"))
