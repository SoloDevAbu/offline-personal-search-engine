"""Original UI/scene drawings and stripped numeric photo fixtures. Development only."""
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
out=Path("fixtures/visual")
def canvas(bg):
    global im,d
    im=Image.new("RGB",(448,448),bg)
    d=ImageDraw.Draw(im)
def save(i):
    im.save(out/f"{i}.png")
def box(x,y,w,h,c,r=5):
    d.rounded_rectangle((x,y,x+w,y+h),radius=r,fill=c)
def label(x,y,s,size=12,c="#143254"):
    d.text((x,y),s,fill=c,font=ImageFont.truetype("DejaVuSans.ttf",size))
for i,base,ink in [(0,"#0857ac","#1e8ff4"),(1,"#16783b","#1ab857")]:
    canvas("#e8eef6")
    box(0,0,83,448,base,0)
    for j in range(9):
        box(11,61+j*35,9,9,"white")
        box(30,63+j*35,40,4,"#aacced")
    label(102,19,"Overview",20)
    for j,total in enumerate(["4,215","8,392","12,867"]):
        x=99+j*113
        box(x,64,103,72,ink)
        label(x+8,77,"Total",11,"white")
        label(x+8,94,total,20,"white")
    box(98,150,331,143,"white")
    for j in range(5):d.line((110,173+j*24,417,173+j*24),fill="#dae1eb")
    d.line([(112+j*19,y) for j,y in enumerate([259,240,246,200,217,221,241,190,203,188,209,180,172,202,185,190,164])],fill=ink,width=4)
    box(98,304,146,128,"white")
    d.arc((121,318,219,416),0,324,ink,19)
    box(254,304,173,128,"white")
    for j,h in enumerate([46,82,50,65,28,77,101,86,88]):
        box(265+j*17,417-h,12,h,ink,0)
    save(i)
for i,bg,fg in [(2,"#151923","#dce8fa"),(3,"#fafafa","#263b54")]:
    canvas(bg)
    box(0,0,448,24,"#414551",0)
    for j in range(3):d.ellipse((8+j*16,8,16+j*16,16),fill=["tomato","gold","green"][j])
    for j in range(23):
        label(10,34+j*17,str(j+1),10,"#718099")
        x=39+(j%4)*19
        for k,w in enumerate(["const ", "result", " = ", "await ", "load(", "item", ");"]):
            label(x,32+j*17,w,12,["#b76cd8",fg,fg,"#e26587","#36a9d4","#cc9354",fg][k]);x+=len(w)*8
    save(i)
canvas("white")
label(44,34,"Quarterly results",21)
for j,h in enumerate([70,118,209,153,241,280]):
    box(57+j*57,352-h,40,h,["tomato","orange","gold","#64c685","#457acc","#9445d0"][j],0)
for y in [353,380,393,406]:box(44,y,357,3,"#939da4",0)
save(4)
canvas("#6024bf")
box(0,0,448,36,"#331270",0)
label(33,11,"Home          Features          Pricing          About",11,"white")
label(38,136,"Build together.",43,"white")
label(43,207,"Turn your ideas into something new.",16,"white")
box(43,255,118,43,"white",21)
label(68,268,"Get started",12,"#5215a6")
save(5)
canvas("#e2e7ed")
box(100,9,241,430,"#101620",30)
box(109,18,223,412,"white",24)
box(186,23,65,13,"black",7)
label(178,113,"Sign in",24)
for i,t in enumerate(["Email","Password"]):
    box(131,176+i*54,179,38,"#e0e5eb")
    label(143,187+i*54,t)
box(131,291,179,39,"#2665ed")
label(195,301,"Log in",15,"white")
save(6)
canvas("#8acaf5")
for x,y in [(82,166),(311,134),(207,65)]:
    d.polygon([(x-211,401),(x,y),(x+211,401)],fill="#59647c")
    d.polygon([(x-67,y+106),(x,y),(x+67,y+106),(x+19,y+78),(x-22,y+111),(x-40,y+78)],fill="white")
box(0,370,448,78,"#25674a",0)
save(7)
for i,color in [(8,"#e92020"),(9,"#215fe4")]:
    canvas("#a1d9fa")
    box(0,259,448,189,"#6e757c",0)
    d.polygon([(64,243),(154,149),(285,149),(363,243)],fill=color)
    d.polygon([(106,221),(162,161),(279,161),(330,221)],fill="#263b50")
    box(214,160,12,70,color,0)
    box(25,224,396,90,color,21)
    for x in [104,341]:
        d.ellipse((x-43,258,x+43,344),fill="#15191f")
        d.ellipse((x-24,277,x+24,325),fill="#ccd3de")
    save(i)
for i,name in enumerate(["coffee.png","chelsea.png","rocket.jpg"],10):
    im=Image.open(Path(sys.argv[1])/name).convert("RGB")
    im.thumbnail((448,448))
    save(i)
