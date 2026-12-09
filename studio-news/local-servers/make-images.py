"""Illustrations for the "Servers on this PC" Sylvite article.

Drawn as SVG (no screenshots, no real user data) in the same style as the
Client installations article, and rendered with headless Chrome and Segoe UI.
Run: python make-images.py <output folder>
"""
import io
import math
import os
import sys

import re
import subprocess
import tempfile
from PIL import Image, ImageFont

OUT = sys.argv[1]
FONTFILES = {400: 'segoeui.ttf', 500: 'segoeui.ttf', 600: 'seguisb.ttf', 700: 'segoeuib.ttf', 800: 'seguibl.ttf'}
CHROME = 'C:/Program Files/Google/Chrome/Application/chrome.exe'
_font_cache = {}


def text_w(s, size, weight=600):
    key = (size, weight)
    if key not in _font_cache:
        _font_cache[key] = ImageFont.truetype('C:/Windows/Fonts/' + FONTFILES[weight], size)
    return _font_cache[key].getlength(s)


FAMILY = {400: 'Inter', 500: 'Inter Medium', 600: 'Inter SemiBold', 700: 'Inter', 800: 'Inter ExtraBold'}

C = {
    'win': '#16181c', 'win2': '#1d1f23', 'surf3': '#25272c', 'surf4': '#2e3036', 'surf5': '#3a3d44',
    'border': '#30333a', 'text': '#ffffff', 'prim': '#c8ccd2', 'sec': '#9196a0',
    'brand': '#b89cff', 'brandhl': 'rgba(184,156,255,0.16)', 'blue': '#4f9cff', 'purple': '#a678ff',
}


def t(x, y, s, size=28, weight=600, fill=C['text'], anchor='start', opacity=1):
    s = s.replace('&', '&amp;').replace('<', '&lt;')
    fw = {400: 400, 500: 400, 600: 600, 700: 700, 800: 900}[weight]
    return (f'<text x="{x}" y="{y}" font-family="Segoe UI" font-weight="{fw}" '
            f'font-size="{size}" fill="{fill}" text-anchor="{anchor}" opacity="{opacity}">{s}</text>')


def rect(x, y, w, h, r=16, fill=C['surf3'], stroke=None, sw=2, extra=''):
    st = f' stroke="{stroke}" stroke-width="{sw}"' if stroke else ''
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}"{st} {extra}/>'


# Lucide icons (24x24 viewBox), drawn as strokes.
ICONS = {
    'rocket': ['M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09z',
               'm12 15-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2z',
               'M9 12H4s.55-3.03 2-4c1.62-1.08 5 0 5 0', 'M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5'],
    'check': ['M20 6 9 17l-5-5'],
    'x': ['M18 6 6 18', 'm6 6 12 12'],
    'boxes': ['M2.97 12.92A2 2 0 0 0 2 14.63v3.24a2 2 0 0 0 .97 1.71l3 1.8a2 2 0 0 0 2.06 0L12 19v-5.5l-5-3-4.03 2.42Z',
              'm7 16.5-4.74-2.85', 'm7 16.5 5-3', 'M7 16.5v5.17',
              'M12 13.5V19l3.97 2.38a2 2 0 0 0 2.06 0l3-1.8a2 2 0 0 0 .97-1.71v-3.24a2 2 0 0 0-.97-1.71L17 10.5l-5 3Z',
              'm17 16.5-5-3', 'm17 16.5 4.74-2.85', 'M17 16.5v5.17',
              'M7.97 4.42A2 2 0 0 0 7 6.13v4.37l5 3 5-3V6.13a2 2 0 0 0-.97-1.71l-3-1.8a2 2 0 0 0-2.06 0l-3 1.8Z',
              'M12 8 7.26 5.15', 'm12 8 4.74-2.85', 'M12 13.5V8'],
    'compass': ['M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20', 'm16.24 7.76-1.804 5.411a2 2 0 0 1-1.265 1.265L7.76 16.24l1.804-5.411a2 2 0 0 1 1.265-1.265z'],
    'upload': ['M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4', 'm17 8-5-5-5 5', 'M12 3v12'],
    'import': ['M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z', 'm3.3 7 8.7 5 8.7-5', 'M12 22V12'],
    'search': ['M11 3a8 8 0 1 0 0 16 8 8 0 1 0 0-16', 'm21 21-4.3-4.3'],
    'chev_left': ['m15 18-6-6 6-6'],
    'plus': ['M5 12h14', 'M12 5v14'],
    'help': ['M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20', 'M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3', 'M12 17h.01'],
    'play': ['M6 3 20 12 6 21Z'],
    'news': ['M4 22h16a2 2 0 0 0 2-2V4a2 2 0 0 0-2-2H8a2 2 0 0 0-2 2v16a2 2 0 0 1-2 2Zm0 0a2 2 0 0 1-2-2v-9c0-1.1.9-2 2-2h2', 'M18 14h-8', 'M15 18h-5', 'M10 6h8v4h-8V6Z'],
    'folder': ['M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z'],
    'link': ['M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71', 'M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71'],
    'copy': ['M8 8h12a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2Z', 'M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2'],
    'trash': ['M3 6h18', 'M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6', 'M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2'],
}


def icon(name, x, y, size=28, color=C['text'], sw=2):
    s = size / 24
    paths = ''.join(f'<path d="{d}"/>' for d in ICONS[name])
    return (f'<g transform="translate({x},{y}) scale({s})" fill="none" stroke="{color}" '
            f'stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round">{paths}</g>')


def svg(w, h, body, defs=''):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">'
            f'<defs>{defs}</defs>{body}</svg>')


def gradient_bg(w, h, stops, gid='bg'):
    s = ''.join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops)
    return (f'<linearGradient id="{gid}" x1="0" y1="0" x2="1" y2="1">{s}</linearGradient>',
            f'<rect width="{w}" height="{h}" fill="url(#{gid})"/>')


SHADOW = ('<filter id="shadow" x="-20%" y="-20%" width="140%" height="140%">'
          '<feDropShadow dx="0" dy="24" stdDeviation="30" flood-color="#000" flood-opacity="0.45"/></filter>')


def app_window(x, y, w, h, title='Sylvite'):
    """A dimmed app window (behind a modal), like Modrinth's article shots."""
    b = f'<g filter="url(#shadow)">{rect(x, y, w, h, 26, C["win"], C["border"], 2)}</g>'
    for i, c in enumerate(['#ff5f57', '#febc2e', '#28c840']):
        b += f'<circle cx="{x + 34 + i * 26}" cy="{y + 32}" r="9" fill="{c}"/>'
    b += t(x + 130, y + 41, title, 24, 600, C['sec'])
    # sidebar + library cards, as quiet shapes
    for i in range(7):
        b += rect(x + 22, y + 92 + i * 64, 40, 40, 12, C['surf3'])
    for row in range(2):
        for col in range(4):
            cx, cy = x + 110 + col * ((w - 160) / 4), y + 140 + row * 300
            b += rect(cx, cy, (w - 200) / 4, 260, 20, C['win2'])
            b += rect(cx + 20, cy + 20, 120, 120, 18, ['#3b2f6e', '#24563f', '#5a3a1f', '#1f4060'][(row + col) % 4])
            b += rect(cx + 20, cy + 162, 180, 18, 9, C['surf4'])
            b += rect(cx + 20, cy + 194, 120, 14, 7, C['surf3'])
    b += rect(x, y, w, h, 26, '#000', extra='opacity="0.5"')
    return b


def modal(x, y, w, h, title):
    b = f'<g filter="url(#shadow)">{rect(x, y, w, h, 28, C["win2"], C["border"], 2)}</g>'
    b += t(x + 40, y + 70, title, 36, 700)
    b += f'<circle cx="{x + w - 58}" cy="{y + 58}" r="26" fill="{C["surf4"]}"/>'
    b += icon('x', x + w - 72, y + 44, 28, C['prim'], 2.4)
    b += f'<line x1="{x}" y1="{y + 112}" x2="{x + w}" y2="{y + 112}" stroke="{C["border"]}" stroke-width="2"/>'
    return b


def chip(x, y, label, selected=False, size=26, pad=26, h=60):
    w = text_w(label, size) + pad * 2 + (34 if selected else 0)
    if selected:
        b = rect(x, y, w, h, 16, C['brandhl'], C['brand'], 2.5)
        b += icon('check', x + pad - 4, y + h / 2 - 13, 26, C['brand'], 3)
        b += t(x + pad + 30, y + h / 2 + size * 0.36, label, size, 600, C['brand'])
    else:
        b = rect(x, y, w, h, 16, C['surf4'], C['surf5'], 2)
        b += t(x + pad, y + h / 2 + size * 0.36, label, size, 600, C['text'])
    return b, w


def monogram(x, y, size, letters, c1, c2, gid):
    d = (f'<linearGradient id="{gid}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{c1}"/>'
         f'<stop offset="1" stop-color="{c2}"/></linearGradient>')
    b = rect(x, y, size, size, size * 0.26, f'url(#{gid})')
    b += t(x + size / 2, y + size / 2 + size * 0.16, letters, size * 0.42, 800, '#fff', 'middle')
    return d, b


def save(svg_str, name, w):
    m = re.search(r'width="(\d+)" height="(\d+)"', svg_str)
    sw, sh = int(m.group(1)), int(m.group(2))
    tmp = tempfile.mkdtemp()
    html, png = os.path.join(tmp, 'page.html'), os.path.join(tmp, 'shot.png')
    open(html, 'w', encoding='utf-8').write(f'<html><body style="margin:0;overflow:hidden">{svg_str}</body></html>')
    subprocess.run([CHROME, '--headless=new', '--disable-gpu', '--hide-scrollbars', f'--window-size={sw},{sh}',
                    f'--screenshot={png}', 'file:///' + html.replace(os.sep, '/')],
                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    Image.open(png).convert('RGB').resize((w, round(w * sh / sw)), Image.LANCZOS).save(os.path.join(OUT, name), 'WEBP', quality=90)
    if name == 'banner.webp':
        open(os.path.join(OUT, 'banner.svg'), 'w', encoding='utf-8').write(svg_str)
    print('wrote', name)


def wrap(text, size, width, weight=400):
    words, lines, cur = text.split(), [], ''
    for wd in words:
        nxt = (cur + ' ' + wd).strip()
        if text_w(nxt, size, weight) > width and cur:
            lines.append(cur)
            cur = wd
        else:
            cur = nxt
    if cur:
        lines.append(cur)
    return lines


ICONS.update({
    'server': ['M4 2h16a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2Z',
               'M4 14h16a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2Z', 'M6 6h.01', 'M6 18h.01'],
    'monitor': ['M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z', 'M8 21h8', 'M12 17v4'],
    'home': ['M3 10a2 2 0 0 1 .71-1.53l7-6a2 2 0 0 1 2.58 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z',
             'M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8'],
    'phone': ['M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2Z', 'M12 18h.01'],
    'stop': ['M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20', 'M9 9h6v6H9z'],
    'settings': ['M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z',
                 'M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z'],
    'dots': ['M12 5h.01', 'M12 12h.01', 'M12 19h.01'],
    'chev_down': ['m6 9 6 6 6-6'],
    'box': ['M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z',
            'm3.3 7 8.7 5 8.7-5', 'M12 22V12'],
})

W, H = 1920, 1280
PURPLE = [(0, '#7b5cff'), (0.55, '#5b8cff'), (1, '#9be7ff')]
VIOLET = [(0, '#3b2a8a'), (0.5, '#9b7bff'), (1, '#e2d8ff')]
TEAL = [(0, '#1d1b5e'), (0.6, '#4a3aa8'), (1, '#6fd3ff')]

SOFTWARE = [
    ('Plugins', 'Paper', 'Fast and the most used. Runs Bukkit and Spigot plugins.', 'P', '#e8e8f0', '#6b6b80', 'Popular'),
    ('Mods', 'Fabric', 'Light, quick to update, great for performance mods.', 'F', '#e2d3b4', '#6e5b3c', None),
    ('Big modpacks', 'NeoForge', 'For large mods like Create on newer versions.', 'N', '#ffb07a', '#8a3d16', None),
    ('No changes', 'Vanilla', 'Plain Minecraft, exactly like Mojang made it.', 'V', '#7fd36b', '#2f6b27', None),
]


def pill(x, y, label, color, fill, size=22, h=40, dot=False):
    w = text_w(label, size) + 36 + (22 if dot else 0)
    b = rect(x, y, w, h, h / 2, fill, color, 2)
    tx = x + 18
    if dot:
        b += f'<circle cx="{x + 22}" cy="{y + h / 2}" r="6" fill="{color}"/>'
        tx += 18
    b += t(tx, y + h / 2 + size * 0.36, label, size, 600, color)
    return b, w


def button(x, y, label, ic=None, primary=False, h=64, size=26):
    w = text_w(label, size, 700) + 56 + (40 if ic else 0)
    fill, fg = (C['brand'], '#1a1230') if primary else (C['surf4'], C['text'])
    b = rect(x, y, w, h, 16, fill)
    tx = x + 28
    if ic:
        b += icon(ic, x + 24, y + h / 2 - 14, 28, fg, 2.6)
        tx += 40
    b += t(tx, y + h / 2 + size * 0.36, label, size, 700, fg)
    return b, w


# ---------- 1. Pick the server software ----------
def host_setup():
    gd, gb = gradient_bg(W, H, PURPLE)
    defs = gd + SHADOW
    body = gb + app_window(110, 90, W - 220, H - 180)
    mx, my, mw, mh = 260, 120, 1400, 1040
    body += f'<g filter="url(#shadow)">{rect(mx, my, mw, mh, 28, C["win2"], C["border"], 2)}</g>'
    pb, pw = pill(mx + 40, my + 40, 'This PC', C['blue'], 'rgba(79,156,255,0.14)')
    body += pb
    body += t(mx + 40 + pw + 18, my + 72, 'New server on this PC', 34, 700)
    sx = mx + mw - 620
    for i, lab in enumerate(['Software', 'Version', 'Settings', 'Create']):
        on = i == 0
        body += f'<circle cx="{sx + 16}" cy="{my + 60}" r="16" fill="{C["brand"] if on else C["surf4"]}"/>'
        body += t(sx + 16, my + 68, str(i + 1), 20, 700, '#1a1230' if on else C['sec'], 'middle')
        body += t(sx + 42, my + 68, lab, 22, 600, C['text'] if on else C['sec'])
        sx += 42 + text_w(lab, 22) + 30
    body += f'<line x1="{mx}" y1="{my + 112}" x2="{mx + mw}" y2="{my + 112}" stroke="{C["border"]}" stroke-width="2"/>'
    body += t(mx + 40, my + 176, 'What do you want to run?', 30, 700)
    cw, ch = (mw - 80 - 3 * 24) / 4, 340
    for i, (goal, name, line, letters, c1, c2, tag) in enumerate(SOFTWARE):
        cx, cy = mx + 40 + i * (cw + 24), my + 210
        sel = i == 0
        body += rect(cx, cy, cw, ch, 24, C['brandhl'] if sel else C['surf3'], C['brand'] if sel else C['surf4'], 3 if sel else 2)
        d, b = monogram(cx + 28, cy + 28, 80, letters, c1, c2, f'sw{i}')
        defs += d
        body += b
        if tag:
            tb, _ = pill(cx + 124, cy + 48, tag, C['brand'], 'rgba(184,156,255,0.14)', 20, 38)
            body += tb
        body += t(cx + 28, cy + 172, goal.upper(), 20, 700, C['sec'])
        body += t(cx + 28, cy + 216, name, 34, 700)
        for j, ln in enumerate(wrap(line, 23, cw - 56)):
            body += t(cx + 28, cy + 262 + j * 32, ln, 23, 400, C['sec'])
    rows = [('plus', 'From a modpack', 'Browse Modrinth modpacks.', 'Browse modpacks', '#b89cff', '#6a4ee0'),
            ('box', 'From one of your instances', 'Same mods and version as an instance you play.', 'Pick instance', '#4f9cff', '#1d4f8a')]
    rw = mw - 80
    for i, (ic, title, desc, btn, c1, c2) in enumerate(rows):
        rx, ry = mx + 40, my + 580 + i * 130
        body += rect(rx, ry, rw, 112, 24, C['surf3'], C['surf4'], 2)
        defs += (f'<linearGradient id="rg{i}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{c1}"/>'
                 f'<stop offset="1" stop-color="{c2}"/></linearGradient>')
        body += rect(rx + 26, ry + 24, 64, 64, 16, f'url(#rg{i})')
        body += icon(ic, rx + 42, ry + 40, 32, '#fff', 2.4)
        body += t(rx + 112, ry + 50, title, 27, 700)
        body += t(rx + 112, ry + 86, desc, 22, 400, C['sec'])
        bw = text_w(btn, 22, 700) + 48
        body += rect(rx + rw - bw - 26, ry + 28, bw, 56, 14, C['surf4'])
        body += t(rx + rw - bw - 2, ry + 64, btn, 22, 700)
    lab = 'More server software'
    sub = ' · Purpur, Forge, Quilt, mods + plugins, Pumpkin and more'
    tw = text_w(lab, 24) + text_w(sub, 24)
    lx = mx + mw / 2 - tw / 2 - 20
    body += t(lx, my + 892, lab, 24, 600, C['prim'])
    body += t(lx + text_w(lab, 24) + 6, my + 892, sub, 24, 400, C['sec'])
    body += icon('chev_down', lx + tw + 16, my + 872, 26, C['sec'], 2.4)
    nb, nw = button(mx + mw - 40 - 160, my + mh - 104, 'Next', primary=True)
    body += nb
    save(svg(W, H, body, defs), 'host-setup.webp', W)


# ---------- 2. A server running on this PC ----------
def server_page():
    gd, gb = gradient_bg(W, H, TEAL)
    defs = gd + SHADOW
    x0, y0, w0, h0 = 110, 90, W - 220, H - 180
    body = gb + f'<g filter="url(#shadow)">{rect(x0, y0, w0, h0, 26, C["win"], C["border"], 2)}</g>'
    for i, c in enumerate(['#ff5f57', '#febc2e', '#28c840']):
        body += f'<circle cx="{x0 + 34 + i * 26}" cy="{y0 + 32}" r="9" fill="{c}"/>'
    body += t(x0 + 130, y0 + 41, 'Sylvite', 24, 600, C['sec'])
    for i in range(7):
        body += rect(x0 + 22, y0 + 92 + i * 64, 40, 40, 12, C['surf3'])
    cx = x0 + 110
    d, b = monogram(cx, y0 + 90, 112, 'S', '#5fd38a', '#1f6b45', 'srv')
    defs += d
    body += b
    body += t(cx + 140, y0 + 140, 'Survival with friends', 42, 700)
    tw = text_w('Survival with friends', 42, 700)
    pb, _ = pill(cx + 160 + tw, y0 + 108, 'Running', '#3ad178', 'rgba(58,209,120,0.14)', 22, 42, dot=True)
    body += pb
    mx_, my_ = cx + 140, y0 + 168
    meta_limit = x0 + w0 - 470
    meta = [('box', 'Paper 1.21.10', None), ('monitor', 'This PC', 'localhost:25566'),
            ('home', 'Home network', '192.168.1.20:25566'), ('phone', 'Bedrock', '192.168.1.20 · port 19132')]
    for ic, a, bval in meta:
        item_w = 34 + text_w(a, 23) + (8 + text_w(bval, 23, 700) if bval else 0)
        if mx_ + item_w > meta_limit:
            mx_, my_ = cx + 140, my_ + 40
        body += icon(ic, mx_, my_, 24, C['sec'], 2.2)
        body += t(mx_ + 34, my_ + 21, a, 23, 400, C['sec'])
        mx_ += 34 + text_w(a, 23)
        if bval:
            body += t(mx_ + 8, my_ + 21, bval, 23, 700, C['text'])
            mx_ += 8 + text_w(bval, 23, 700)
        mx_ += 34
    bx = x0 + w0 - 60
    for ic in ['dots', 'settings']:
        bx -= 64
        body += f'<circle cx="{bx + 32}" cy="{y0 + 140}" r="32" fill="{C["surf3"] if ic == "settings" else "none"}"/>'
        body += icon(ic, bx + 18, y0 + 126, 28, C['prim'], 2.4)
        bx -= 12
    sb, sw_ = button(0, 0, 'Stop', 'stop')
    body += f'<g transform="translate({bx - sw_ - 10},{y0 + 108})">{sb}</g>'
    ty = y0 + 280
    tabs = [('Overview', True), ('Content', False), ('Files', False), ('Backups', False), ('Analytics', False)]
    tx = cx
    for lab, on in tabs:
        w = text_w(lab, 24) + 48
        if on:
            body += rect(tx, ty, w, 56, 18, C['brandhl'])
        body += t(tx + 24, ty + 37, lab, 24, 600, C['brand'] if on else C['prim'])
        tx += w + 14
    sy = ty + 96
    stats = [('CPU', '18%'), ('Memory', '2.1 / 4 GB'), ('Players', '3 / 20'), ('Storage', '612 MB')]
    sw = (w0 - 170 - 3 * 24) / 4
    for i, (lab, val) in enumerate(stats):
        sx = cx + i * (sw + 24)
        body += rect(sx, sy, sw, 130, 22, C['win2'], C['surf3'], 2)
        body += t(sx + 28, sy + 50, lab, 22, 600, C['sec'])
        body += t(sx + 28, sy + 100, val, 36, 700)
    ky = sy + 160
    kh = y0 + h0 - 40 - ky
    body += rect(cx, ky, w0 - 170, kh, 22, '#0f1013', C['surf3'], 2)
    lines = [
        ('#9196a0', '[12:04:11 INFO]: Starting minecraft server version 1.21.10'),
        ('#9196a0', '[12:04:12 INFO]: Loading properties'),
        ('#9196a0', '[12:04:16 INFO]: Preparing level "world"'),
        ('#7fd36b', '[12:04:21 INFO]: Done (8.912s)! For help, type "help"'),
        ('#c8ccd2', '[12:06:40 INFO]: Alex joined the game'),
        ('#c8ccd2', '[12:07:02 INFO]: Sam joined the game'),
        ('#c8ccd2', '[12:07:15 INFO]: <Alex> the nether portal is ready'),
        ('#c8ccd2', '[12:09:58 INFO]: Robin joined the game'),
    ]
    for i, (col, ln) in enumerate(lines):
        body += (f'<text x="{cx + 32}" y="{ky + 56 + i * 44}" font-family="Consolas" font-size="24" '
                 f'fill="{col}">{ln.replace("&", "&amp;").replace("<", "&lt;")}</text>')
    body += rect(cx + 20, ky + kh - 80, w0 - 210, 60, 14, C['win2'])
    body += t(cx + 46, ky + kh - 41, 'Send a command…', 22, 400, C['sec'])
    save(svg(W, H, body, defs), 'server-page.webp', W)


# ---------- 3. Closing Sylvite while a server runs ----------
def close_popup():
    gd, gb = gradient_bg(W, H, VIOLET)
    defs = gd + SHADOW
    body = gb + app_window(110, 90, W - 220, H - 180)
    mw, mh = 1000, 560
    mx, my = (W - mw) / 2, (H - mh) / 2
    body += modal(mx, my, mw, mh, 'Survival with friends is still running')
    text = 'Players can keep playing if Sylvite keeps running in the background, in the tray by the clock.'
    for j, ln in enumerate(wrap(text, 27, mw - 80)):
        body += t(mx + 40, my + 180 + j * 40, ln, 27, 400, C['prim'])
    ry = my + 280
    body += rect(mx + 40, ry, mw - 80, 104, 20, C['win'])
    d, b = monogram(mx + 64, ry + 20, 64, 'S', '#5fd38a', '#1f6b45', 'cp')
    defs += d
    body += b
    body += t(mx + 150, ry + 50, 'Survival with friends', 27, 700)
    body += t(mx + 150, ry + 84, 'Paper 1.21.10 · 3 players online', 22, 400, C['sec'])
    fy = my + mh - 120
    body += rect(mx + 40, fy + 12, 40, 40, 10, C['surf3'], C['surf5'], 2)
    body += t(mx + 96, fy + 42, 'Don’t ask me again', 24, 500, C['prim'])
    sb, sw = button(0, 0, 'Stop and close', 'stop')
    sb = sb.replace(C['surf4'], '#e0475b', 1)
    kb, kw = button(0, 0, 'Keep running')
    kb = kb.replace(f'fill="{C["surf4"]}"', f'fill="none" stroke="{C["surf5"]}" stroke-width="2"', 1)
    body += f'<g transform="translate({mx + mw - 40 - sw},{fy})">{sb}</g>'
    body += f'<g transform="translate({mx + mw - 40 - sw - 16 - kw},{fy})">{kb}</g>'
    save(svg(W, H, body, defs), 'close-popup.webp', W)


# ---------- Thumbnail / banner ----------
def thumbnail():
    w, h = 1920, 1080
    defs = ('<linearGradient id="tb" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#2a1d5e"/>'
            '<stop offset="1" stop-color="#140f2e"/></linearGradient>'
            '<linearGradient id="gloss" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffffff" stop-opacity="0.22"/>'
            '<stop offset="1" stop-color="#ffffff" stop-opacity="0.04"/></linearGradient>'
            '<radialGradient id="glow" cx="0.5" cy="0.5" r="0.5"><stop offset="0" stop-color="#b89cff" stop-opacity="0.45"/>'
            '<stop offset="1" stop-color="#b89cff" stop-opacity="0"/></radialGradient>' + SHADOW)
    body = f'<rect width="{w}" height="{h}" fill="url(#tb)"/>'
    s = 120
    for row in range(-2, 18):
        for col in range(-2, 20):
            cx = col * s * 1.0 + (row % 2) * s * 0.5
            cy = row * s * 0.58
            top = f'M{cx} {cy} l{s/2} {s*0.29} l{-s/2} {s*0.29} l{-s/2} {-s*0.29}Z'
            left = f'M{cx - s/2} {cy + s*0.29} l{s/2} {s*0.29} v{s*0.58} l{-s/2} {-s*0.29}Z'
            right = f'M{cx} {cy + s*0.58} l{s/2} {-s*0.29} v{s*0.58} l{-s/2} {s*0.29}Z'
            k = (row * 7 + col * 3) % 5
            body += f'<path d="{top}" fill="#ffffff" opacity="{0.035 + k*0.008}"/>'
            body += f'<path d="{left}" fill="#000000" opacity="{0.10 + k*0.01}"/>'
            body += f'<path d="{right}" fill="#000000" opacity="{0.18 + k*0.01}"/>'
    servers = [('S', '#5fd38a', '#1f6b45', 'Running', '#3ad178'), ('C', '#ffb07a', '#8a3d16', 'Running', '#3ad178'),
               ('P', '#e8e8f0', '#6b6b80', 'Starting', '#ffb84d')]
    for i, (letters, c1, c2, status, col) in enumerate(servers):
        y = 300 + i * 170
        x = 330 + i * 40
        card = rect(x, y, 640, 130, 32, '#ffffff', extra='opacity="0.10"')
        body += f'<g filter="url(#shadow)">{card}</g>'
        body += rect(x, y, 640, 130, 32, 'url(#gloss)', 'rgba(255,255,255,0.25)', 2)
        d, b = monogram(x + 26, y + 21, 88, letters, c1, c2, f'tm{i}')
        defs += d
        body += b
        body += rect(x + 140, y + 38, 260, 22, 11, '#ffffff', extra='opacity="0.75"')
        body += rect(x + 140, y + 76, 180, 16, 8, '#ffffff', extra='opacity="0.35"')
        pw = text_w(status, 22) + 58
        body += rect(x + 610 - pw, y + 44, pw, 42, 21, 'rgba(0,0,0,0.25)', col, 2)
        body += f'<circle cx="{x + 610 - pw + 22}" cy="{y + 65}" r="6" fill="{col}"/>'
        body += t(x + 610 - pw + 38, y + 73, status, 22, 600, col)
    rx, ry, r = 1440, 540, 170
    body += f'<circle cx="{rx}" cy="{ry}" r="{r*1.9}" fill="url(#glow)"/>'
    body += f'<g filter="url(#shadow)"><circle cx="{rx}" cy="{ry}" r="{r}" fill="#2a1f4d"/></g>'
    body += f'<circle cx="{rx}" cy="{ry}" r="{r}" fill="url(#gloss)" stroke="rgba(255,255,255,0.25)" stroke-width="3"/>'
    body += icon('server', rx - 100, ry - 100, 200, '#ffffff', 1.6)
    save(svg(w, h, body, defs), 'banner.webp', w)


for f in (thumbnail, host_setup, server_page, close_popup):
    f()
