"""生成便签应用图标（多尺寸 ICO）——用于嵌入 exe 资源，替换任务栏/Alt+Tab/托盘的默认通用图标。

设计：蓝色便签卡片 + 折角 + 横线文字，简洁、在小尺寸下仍可辨认。
"""
from PIL import Image, ImageDraw

OUT = r"D:\DSH\bianqian\assets\app.ico"
SIZES = [16, 24, 32, 48, 64, 128, 256]

# 配色与程序主题一致：主蓝 rgb(26,115,232) 与浅色便签纸
BLUE = (26, 115, 232, 255)
BLUE_DARK = (20, 86, 180, 255)
PAPER = (248, 250, 252, 255)
LINE = (150, 166, 190, 255)
FOLD = (206, 220, 240, 255)


def draw_icon(size):
    # 用超采样绘制再缩小，得到平滑边缘
    ss = 4
    S = size * ss
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    margin = int(S * 0.08)
    r = int(S * 0.18)

    # 卡片主体（圆角矩形）
    d.rounded_rectangle([margin, margin, S - margin, S - margin], radius=r, fill=BLUE)
    # 内层纸张
    pad = int(S * 0.14)
    d.rounded_rectangle([margin + pad, margin + pad, S - margin - pad, S - margin - pad],
                        radius=int(r * 0.55), fill=PAPER)

    # 右下折角
    fold = int(S * 0.26)
    fx1 = S - margin - pad
    fy1 = S - margin - pad
    d.polygon([(fx1 - fold, fy1), (fx1, fy1 - fold), (fx1, fy1)], fill=FOLD)

    # 三条文字横线（小尺寸时只画两条，避免糊成一团）
    line_cnt = 3 if size >= 24 else 2
    lx0 = margin + pad + int(S * 0.085)
    lx1 = S - margin - pad - int(S * 0.085)
    line_h = max(1, int(S * 0.055))
    top = margin + pad + int(S * 0.10)
    gap = int(S * 0.115)
    for i in range(line_cnt):
        y = top + i * gap
        if y + line_h > fy1 - fold // 2:
            break
        right = lx1 if i < line_cnt - 1 else lx1 - int((lx1 - lx0) * 0.32)
        d.rounded_rectangle([lx0, y, right, y + line_h], radius=line_h // 2, fill=LINE)

    return img.resize((size, size), Image.LANCZOS)


def main():
    import os
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    frames = [draw_icon(s) for s in SIZES]
    # 以最大尺寸为基准保存多帧 ICO
    frames[-1].save(OUT, format="ICO", sizes=[(s, s) for s in SIZES])
    print(f"已生成 {OUT}，包含尺寸: {SIZES}，文件大小 {os.path.getsize(OUT)} 字节")


if __name__ == "__main__":
    main()
