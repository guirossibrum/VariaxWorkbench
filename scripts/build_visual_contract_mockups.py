"""Original synthetic SVG diagrams of the proposed component contracts.

No vendor imagery, typography, glyph paths, resources or runtime is used.
"""
import html
from pathlib import Path
import textwrap


def svg(title, height, desc=None, extra_style=''):
    description = desc or (
        'Original specification diagram with synthetic data. '
        'Proposed behavior, not implemented GUI or a vendor screenshot.'
    )
    return [f'<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="{height}" viewBox="0 0 1280 {height}" role="img" aria-labelledby="title desc">',
            f'<title id="title">{html.escape(title)}</title>',
            f'<desc id="desc">{html.escape(description)}</desc>',
            '<style>text{font-family:sans-serif;font-size:14px;fill:#ebebeb}.title{font-size:18px;font-weight:bold}.muted{fill:#c0c0c0}'
            + extra_style + '</style>',
            f'<rect width="1280" height="{height}" fill="#000000"/>']


def text(out, x, y, value, cls=''):
    out.append(f'<text x="{x}" y="{y}" class="{cls}">{html.escape(value)}</text>')


def box(out, x, y, w, h, fill='#222222', stroke='none'):
    out.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="{fill}" stroke="{stroke}" stroke-width="2"/>')


def paragraph(out, x, y, value, width=65):
    for i, line in enumerate(textwrap.wrap(value, width)):
        text(out, x, y + i * 20, line)


def mapping():
    out = svg('Annotated visual hierarchy comparison', 760)
    text(out, 24, 32, 'REFERENCE HIERARCHY / GUITAR / POD', 'title')
    text(out, 24, 57, 'Original schematics. Reference column reconstructs XML hierarchy only; all task behavior is proposed.', 'muted')
    for i, (title, context, canvas, inspector, library) in enumerate([
        ('Resource reconstruction', '60 / 48 authored-unit bars', 'Task canvas / custom composition unknown', 'Category + parameter panes', '250 authored-unit utility pane'),
        ('Variax local editor proposal', 'T-Model / Bank 1 / Slot 2 / Unsaved', 'Modeled virtual pickups (not piezo sensors)', 'Body | Pickups | Wiring | Tuning', 'Local guitar documents'),
        ('POD local library proposal', 'PODxt Live / Tone A / source file', 'Recovered metadata; unsupported editing', 'Raw model ID + unverified reason', 'Family-scoped local tones')]):
        x = 24 + i * 416
        text(out, x, 96, title, 'title')
        box(out, x, 112, 400, 44, '#0f0f0f')
        text(out, x + 12, 140, '1  Global navigation / offline scope')
        box(out, x, 164, 400, 44)
        text(out, x + 12, 192, '2  ' + context)
        box(out, x, 216, 286, 224, '#0f0f0f')
        paragraph(out, x + 12, 244, '3  ' + canvas, 30)
        if i == 1:
            out.append(f'<path d="M{x+50} 340 Q{x+20} 300 {x+100} 308 L{x+250} 308 L{x+250} 336 L{x+100} 336 Q{x+20} 390 {x+50} 340Z" fill="#424242" stroke="#c0c0c0"/>')
            for dx in (110, 156):
                box(out, x + dx, 309, 12, 26, '#78dce8')
            text(out, x + 12, 405, 'Original symbolic guitar geometry', 'muted')
        box(out, x + 294, 216, 106, 414)
        paragraph(out, x + 304, 244, '5  ' + library, 11)
        box(out, x, 448, 286, 182, '#0f0f0f')
        paragraph(out, x + 12, 476, '4  ' + inspector, 30)
        paragraph(out, x + 12, 556, 'Named value + units. Numeric entry accompanies any knob.', 30)
        box(out, x, 638, 400, 44)
        text(out, x + 12, 665, '6  Persistent status / capability reason')
    text(out, 24, 718, 'Proposed full layout: 60 / 48 / 24 chrome, 250 library; 4/8/12/16/24 spacing; 32 minimum targets.', 'muted')
    out.append('</svg>')
    return '\n'.join(out) + '\n'


def states():
    out = svg('Save, capability and responsive state contracts', 1040)
    text(out, 24, 32, 'STATE CONTRACTS / ORIGINAL SYNTHETIC REVIEW BOARD', 'title')
    cards = [
        ('Dirty document / blocking prompt', 'Unsaved: T-Model - rehearsal', 'Save new copy | Discard | Cancel', 'Tab cycles only these three actions. Default focus: Cancel; restore invoker on cancel. Background edit and navigation stay blocked.'),
        ('Failed save / keep work', 'Copy not saved: destination exists', 'Choose new path | Cancel', 'Keep document dirty and retain the pending action. Never imply overwrite or successful save. No operation continues after failure.'),
        ('Successful save / pending action', 'Saved new copy: rehearsal-02.vwp', 'Continue guarded pending action', 'Success text appears only after the existing atomic save API returns success. A cancelled picker is not success.'),
        ('Empty local library', 'No local presets in this family', 'Open local file', 'A malformed file preserves the prior document and selection. Search and empty results never imply cross-family conversion.'),
        ('Unsupported model / hardware locked', 'Parameter definition unverified', 'Raw ID visible / hardware access locked', 'Separate unsupported editing from offline hardware lock. Both reasons are reachable by keyboard. No backend initialization.'),
        ('Compact layout / 150% and 200%', '1024 x 768 logical: Library drawer', '32 target / 20 line / 2 focus border', 'Stack inspector columns; keep values and units visible. Long labels wrap, filenames reveal full paths on focus. No text below 14.')]
    for i, (title, message, actions, note) in enumerate(cards):
        x = 24 + (i % 2) * 628
        y = 68 + (i // 2) * 310
        box(out, x, y, 604, 286, '#0f0f0f')
        text(out, x + 16, y + 30, title, 'title')
        box(out, x + 16, y + 48, 572, 44, '#222222', '#78dce8')
        text(out, x + 28, y + 76, message)
        text(out, x + 16, y + 124, actions)
        paragraph(out, x + 16, y + 162, note, 64)
        text(out, x + 16, y + 264, 'Proposed contract; verify future egui implementation separately.', 'muted')
    text(out, 24, 1020, 'Focus is an outline; selection has a marker + label. Neither is conveyed by color alone.', 'muted')
    out.append('</svg>')
    return '\n'.join(out) + '\n'


def _panel(out, x, y, w, h, title, lines, fill='#222222', stroke='#5a5a5a'):
    box(out, x, y, w, h, fill, stroke)
    text(out, x + 8, y + 16, title, 'small')
    for i, line in enumerate(lines):
        text(out, x + 8, y + 32 + i * 13, line, 'small')


def _slots(out, x, y, w, h, labels):
    gap = 4
    count = len(labels)
    each = (w - gap * (count - 1)) / count
    for i, label in enumerate(labels):
        sx = x + i * (each + gap)
        box(out, sx, y, each, h, '#141414', '#78dce8')
        text(out, sx + 8, y + h / 2 + 4, label, 'small')


def _guitar(out, x, y, w, h, caption='Guitar picture'):
    box(out, x, y, w, h, '#161616', '#5a5a5a')
    text(out, x + 8, y + 16, caption, 'small')
    cx, cy = x + w * 0.42, y + h * 0.55
    out.append(
        f'<path d="M{cx-18} {cy+70} L{cx-8} {cy-40} L{cx+8} {cy-70} L{cx+22} {cy-40} '
        f'L{cx+36} {cy+70} Z" fill="#3a3a3a" stroke="#c0c0c0"/>'
    )
    for dx in (-6, 28):
        box(out, cx + dx, cy - 10, 10, 22, '#78dce8')


def _hd_face(out, ox, oy, proposed):
    """Regions follow wb2.xml proportions on a 1024 by 680 window."""
    stroke = '#78dce8' if proposed else '#6a6a6a'
    _panel(out, ox, oy, 240, 50, 'Connect status' if not proposed else 'detect.rs',
           ['Not Connected', 'icon + spinner'] if not proposed else ['Retry guitar connection', 'status_line after 0x70005'],
           '#1b1b1b', stroke)
    box(out, ox + 248, oy + 4, 760, 42, '#1b1b1b', stroke)
    box(out, ox + 256, oy + 12, 28, 26, '#141414', stroke)
    text(out, ox + 262, oy + 29, 'link', 'small')
    _slots(out, ox + 292, oy + 10, 560 if proposed else 700, 30,
           ['Neck', '2', 'Middle', '4', 'Bridge'])
    if proposed:
        box(out, ox + 868, oy + 10, 60, 30, '#141414', stroke)
        text(out, ox + 876, oy + 29, 'Undo', 'small')
        box(out, ox + 934, oy + 10, 60, 30, '#141414', stroke)
        text(out, ox + 942, oy + 29, 'Redo', 'small')
    _panel(out, ox, oy + 50, 246, 556,
           'Model list' if not proposed else 'librarian.rs rows',
           ['Download  Upload  Upload all'] if not proposed else ['Download selected', 'Upload selected', 'Upload all'],
           '#1b1b1b', stroke)
    for i, name in enumerate(['Bank 1 · 1', 'Bank 1 · 2', 'Bank 1 · 3', 'Bank 1 · 4', 'Bank 1 · 5', 'Bank 2 · 1']):
        text(out, ox + 12, oy + 118 + i * 18, name, 'small')
    text(out, ox + 12, oy + 240, '12 banks, 5 slots, scroll', 'small')
    _panel(out, ox + 250, oy + 50, 322, 40,
           'Body menu' if not proposed else 'controls.rs Selector',
           ['body name'] if not proposed else ['HD body name, not a fourth tab'],
           '#1b1b1b', stroke)
    _guitar(
        out, ox + 250, oy + 92, 322, 300,
        'body_canvas.rs + body_scene.rs' if proposed else 'Guitar picture',
    )
    _panel(out, ox + 578, oy + 50, 430, 36,
           'Pickups | Strings | Pots' if not proposed else 'Tab::Pickups | Strings | Tab::Controls',
           [], '#1b1b1b', stroke)
    _panel(out, ox + 578, oy + 90, 430, 302,
           'Pickup settings' if not proposed else 'knobs.rs + pickup_positions.rs',
           ['Wiring    Polarity', 'Neck | Middle | Bridge', 'Pickup menu', 'Position   Angle   Level']
           if not proposed else
           ['Shown: Pickups tab', 'Strings tab: tuning_panel.rs grid', 'plus pitch, cents, mix', 'Pots tab: guitar.rs Controls'],
           '#1b1b1b', stroke)
    _panel(out, ox + 250, oy + 400, 758, 150,
           'Body carousel' if not proposed else 'thumbnails from bank_strip',
           ['six body thumbnails, caption, slider'] if not proposed else ['one scrolling row, shared thumbnail load'],
           '#1b1b1b', stroke)
    for i in range(6):
        box(out, ox + 270 + i * 70, oy + 468, 52, 64, '#2a2a2a', stroke)
    _panel(out, ox + 250, oy + 556, 758, 50,
           'Preset volume          Magnetics blend' if not proposed else 'two sliders, guitar.rs trim pattern',
           ['bottom bar'] if not proposed else ['preset volume is not output trim'],
           '#1b1b1b', stroke)


def _dialogs(out, y, proposed):
    text(out, 24, y, 'Dialogs, same relative arrangement as the XML files', 'title')
    y += 12
    _panel(out, 16, y, 400, 150,
           'String levels  640×200' if not proposed else 'string_volume.rs shell',
           ['Lo E   A   D   G   B   Hi E', 'six fields', 'OK          Cancel'] if not proposed
           else ['same six fields', 'HD payload, not the 1.75 encoding', 'OK          Cancel'],
           '#1b1b1b', '#78dce8' if proposed else '#6a6a6a')
    _panel(out, 428, y, 360, 150,
           'Alternate tunings  540×344' if not proposed else 'tuning_presets.rs shell',
           ['Guitar list    >> <<    User list', 'Rename              Rename Delete', 'Close'] if not proposed
           else ['two lists, copy arrows', 'rename and delete stay here', 'Close'],
           '#1b1b1b', '#78dce8' if proposed else '#6a6a6a')
    _panel(out, 800, y, 200, 150,
           'Progress  280×120' if not proposed else 'device_sync.rs modal',
           ['Downloading...', '2 of 60', 'Cancel'] if not proposed else ['n of 60', 'Cancel stops the worker'],
           '#1b1b1b', '#78dce8' if proposed else '#6a6a6a')
    _panel(out, 1012, y, 248, 150,
           'Device info  400×150' if not proposed else 'new dialog, #507 label',
           ['picture', 'Device  Version  Interface', 'Rescan            Close'] if not proposed
           else ['placeholder until #474', 'name, version, interface', 'Rescan uses detect'],
           '#1b1b1b', '#78dce8' if proposed else '#6a6a6a')


def original_layout():
    desc = (
        'Synthetic wireframe of Workbench HD 2.15 regions. '
        'Rectangles follow the bundled window XML proportions. '
        'No vendor pixels, glyphs, or artwork.'
    )
    out = svg('Workbench HD 2.15 regions', 920, desc, '.small{font-size:11px;fill:#c8c8c8}')
    text(out, 24, 28, 'WORKBENCH HD 2.15  ·  1024×680 main window', 'title')
    text(out, 24, 46, 'Positions from wb2.xml and the dialog XML. Labels are ours.', 'muted')
    _hd_face(out, 128, 58, False)
    _dialogs(out, 690, False)
    out.append('</svg>')
    return '\n'.join(out) + '\n'


def proposed_layout():
    desc = (
        'Synthetic wireframe of the Workbench HD tab using existing Variax Workbench components. '
        'Region positions match the original window. No vendor pixels, glyphs, or artwork.'
    )
    out = svg('Workbench HD tab, our components', 980, desc, '.small{font-size:11px;fill:#c8c8c8}')
    text(out, 24, 28, 'WORKBENCH HD TAB  ·  same regions, existing components', 'title')
    text(out, 24, 46, 'Shell chrome wraps the original arrangement. Nothing here is a new control style.', 'muted')
    box(out, 128, 54, 1008, 26, '#1b1b1b', '#78dce8')
    text(out, 140, 71, 'shell/mod.rs header', 'small')
    box(out, 128, 82, 1008, 26, '#1b1b1b', '#78dce8')
    text(out, 140, 99, 'shell/tabs.rs    Home    Variax    PODxt    Workbench HD', 'small')
    _hd_face(out, 128, 112, True)
    box(out, 128, 724, 1008, 26, '#1b1b1b', '#78dce8')
    text(out, 140, 741, 'shell/mod.rs status_line', 'small')
    _dialogs(out, 768, True)
    out.append('</svg>')
    return '\n'.join(out) + '\n'


def main():
    from inspect_firmware import preserve
    root = Path(__file__).resolve().parents[1] / 'docs/visual'
    pages = [
        ('workflow-comparison.svg', mapping()),
        ('responsive-states.svg', states()),
        ('workbench-hd-original-layout.svg', original_layout()),
        ('workbench-hd-proposed.svg', proposed_layout()),
    ]
    for name, content in pages:
        preserve(root / name, content.encode())
        print(root / name)


if __name__ == '__main__':
    main()
