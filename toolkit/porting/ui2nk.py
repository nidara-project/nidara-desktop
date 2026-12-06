#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Translate a GTK interface file (.ui XML or Blueprint) into Nidara Kit code.

Prototype for #1275. It follows `.claude/skills/nidara/references/porting.md` and reads the
component map in `toolkit/gallery/catalogue.json`. For every file it prints a Rust sketch of the
view (one function per top-level object) and, with --report, how many interface nodes came across
without a hand edit.

    toolkit/porting/ui2nk.py FILE...            # Rust sketch on stdout
    toolkit/porting/ui2nk.py --report FILE...   # coverage table only
    toolkit/porting/ui2nk.py --json FILE...     # coverage as JSON

The sketch is a starting point, not a build: values the GTK widgets held become `m.<field>`
reads on the app's model, handlers become action names, and every node the Kit cannot express
yet is a `MISSING` marker (a Kit issue, never a stand-in). Python 3 standard library only.
"""
import json
import os
import re
import sys
import xml.etree.ElementTree as ET

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CATALOGUE = os.path.join(ROOT, "toolkit", "gallery", "catalogue.json")


# ---------------------------------------------------------------- the tree both readers build

class Obj:
    def __init__(self, cls, ident=None):
        self.cls = cls  # "Gtk.Label", "Adw.ActionRow", "$NautilusPathBar"
        self.id = ident
        self.props = {}  # name -> Value
        self.children = []  # (slot or None, Obj)
        self.signals = []  # (name, handler)
        self.styles = []
        self.menu_items = 0  # for a menu: how many items it holds


class Value:
    def __init__(self, kind, text=None, obj=None):
        self.kind = kind  # "lit", "tr" (translatable), "bind", "obj"
        self.text = text
        self.obj = obj


def norm_class(name, xml=False):
    """GtkLabel / Label (Blueprint's default namespace) / Gtk.Label → Gtk.Label.

    In XML a class without a GTK prefix is the app's own (BaobabNameCell → $BaobabNameCell)."""
    if name.startswith("$"):
        return name
    m = re.match(r"^(Gtk|Adw|Gio|Gdk)([A-Z]\w*)$", name)
    if m:
        return f"{m.group(1)}.{m.group(2)}"
    if "." not in name:
        return ("$" + name) if xml else ("Gtk." + name)
    return name


# ---------------------------------------------------------------- .ui (GtkBuilder XML)

def read_ui(path):
    tree = ET.parse(path)
    tops = []
    for el in tree.getroot():
        if el.tag in ("object", "template"):
            tops.append(ui_object(el))
        elif el.tag == "menu":
            tops.append(ui_menu(el))
    return tops


def ui_object(el):
    cls = el.get("parent") if el.tag == "template" else el.get("class")
    o = Obj(norm_class(cls or "GtkWidget", xml=True), el.get("id"))
    for sub in el:
        if sub.tag == "property":
            inner = sub.find("object")
            if inner is not None:
                o.props[sub.get("name").replace("_", "-")] = Value("obj", obj=ui_object(inner))
            elif sub.get("bind-source"):
                o.props[sub.get("name").replace("_", "-")] = Value("bind", f"{sub.get('bind-source')}.{sub.get('bind-property')}")
            else:
                kind = "tr" if sub.get("translatable") == "yes" else "lit"
                o.props[sub.get("name").replace("_", "-")] = Value(kind, (sub.text or "").strip())
        elif sub.tag == "binding":
            o.props[sub.get("name").replace("_", "-")] = Value("bind", "expression")
        elif sub.tag == "child":
            for c in sub:
                if c.tag == "object":
                    o.children.append((sub.get("type"), ui_object(c)))
        elif sub.tag == "signal":
            o.signals.append((sub.get("name"), sub.get("handler")))
        elif sub.tag == "style":
            o.styles += [c.get("name") for c in sub if c.tag == "class"]
    return o


def ui_menu(el):
    o = Obj("menu", el.get("id"))
    o.menu_items = len(el.findall(".//item"))
    return o


# ---------------------------------------------------------------- Blueprint

TOKEN = re.compile(r"""
    (?P<ws>\s+|//[^\n]*|/\*.*?\*/)
  | (?P<str>"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')
  | (?P<arrow>=>)
  | (?P<punct>[{}\[\]();:,|])
  | (?P<word>[$A-Za-z_][\w.\-$]*(?:::[\w\-]+)?|-?\d+(?:\.\d+)?)
  | (?P<other>.)
""", re.S | re.X)


def tokens(text):
    out = []
    for m in TOKEN.finditer(text):
        if m.lastgroup == "ws":
            continue
        out.append(m.group())
    return out


class Blp:
    def __init__(self, text):
        self.t = tokens(text)
        self.i = 0

    def peek(self, k=0):
        return self.t[self.i + k] if self.i + k < len(self.t) else None

    def next(self):
        tok = self.peek()
        self.i += 1
        return tok

    def skip_block(self, open_, close):
        depth = 0
        while self.peek() is not None:
            tok = self.next()
            if tok == open_:
                depth += 1
            elif tok == close:
                depth -= 1
                if depth == 0:
                    return

    def skip_statement(self):
        depth = 0
        while self.peek() is not None:
            tok = self.next()
            if tok in "([{":
                depth += 1
            elif tok in ")]}":
                depth -= 1
            elif tok == ";" and depth == 0:
                return

    def document(self):
        tops = []
        while self.peek() is not None:
            tok = self.peek()
            if tok == "using":
                self.skip_statement()
            elif tok == "template":
                self.next()
                self.next()  # $Name
                parent = "Gtk.Widget"
                if self.peek() == ":":
                    self.next()
                    parent = self.next()
                tops.append(self.body(Obj(norm_class(parent))))
            elif tok == "menu":
                tops.append(self.menu())
            elif is_type(tok):
                tops.append(self.object())
            else:
                self.next()
        return tops

    def object(self):
        cls = self.next()
        ident = None
        if self.peek() not in ("{", None):
            ident = self.next()
        return self.body(Obj(norm_class(cls), ident))

    def menu(self):
        self.next()  # menu
        o = Obj("menu")
        if self.peek() != "{":
            o.id = self.next()
        start = self.i
        self.skip_block("{", "}")
        o.menu_items = sum(1 for tok in self.t[start:self.i] if tok == "item")
        return o

    def body(self, o):
        if self.peek() != "{":
            return o
        self.next()
        while self.peek() not in ("}", None):
            tok = self.peek()
            if tok == "[":
                self.next()
                slot = self.next()
                while self.peek() != "]":
                    self.next()
                self.next()
                if is_type(self.peek()):
                    o.children.append((slot, self.object()))
            elif tok == "styles":
                self.next()
                start = self.i
                self.skip_block("[", "]")
                o.styles += [s.strip("\"'") for s in self.t[start:self.i] if s[0] in "\"'"]
            elif tok == "menu":
                o.children.append((None, self.menu()))
            elif is_type(tok) and self.peek(1) in ("{",) or (is_type(tok) and self.peek(2) == "{" and self.peek(1) not in (":", "=>")):
                o.children.append((None, self.object()))
            elif self.peek(1) == ":":
                name = self.next()
                self.next()
                o.props[name.replace("_", "-")] = self.value()
            elif self.peek(1) == "=>":
                name = self.next()
                self.next()
                handler = self.next()
                o.signals.append((name, handler))
                self.skip_statement()
            elif tok[0].islower() and self.peek(1) in ("{", "["):
                # layout { }, accessibility { }, items [ ], responses [ ], setters { }…
                self.next()
                self.skip_block(self.peek(), "}" if self.peek() == "{" else "]")
            else:
                self.next()
        self.next()
        return o

    def value(self):
        tok = self.peek()
        if tok in ("_", "C_") and self.peek(1) == "(":
            self.next()
            self.next()
            text = self.next().strip("\"'")
            while self.peek() not in (")", None):
                self.next()
            self.next()
            if self.peek() == ";":
                self.next()
            return Value("tr", text)
        if tok == "bind":
            self.next()
            src = self.next()
            self.skip_statement()
            return Value("bind", src)
        if is_type(tok) and (self.peek(1) == "{" or self.peek(2) == "{"):
            v = Value("obj", obj=self.object())
            if self.peek() == ";":
                self.next()
            return v
        start = self.i
        self.skip_statement()
        raw = " ".join(self.t[start:self.i - 1])
        return Value("lit", raw.strip("\"'"))


def is_type(tok):
    return bool(tok) and (tok[0] == "$" or tok[0].isupper())


def read_blp(path):
    return Blp(open(path, encoding="utf-8").read()).document()


# ---------------------------------------------------------------- the rules (porting.md)

# Containers whose child or children carry over as they are.
WRAPPERS = {"Gtk.Widget", "Adw.Bin", "Adw.Clamp", "Adw.BreakpointBin", "Gtk.Viewport", "Adw.ToolbarView", "Gtk.WindowHandle"}
# The Kit's frame draws these; the port gives Page { title }.
FRAME = {"Adw.HeaderBar", "Gtk.HeaderBar", "Adw.WindowTitle"}
NON_VISUAL = re.compile(r"Gesture|Controller|SizeGroup|StringList|Adjustment|Model$|Filter$|Sorter$|"
                        r"Factory$|Expression|^Gtk\.Shortcut$|Trigger|Breakpoint$|Selection$|ListStore|"
                        r"DropTarget|DragSource|^Adw\.Layout$|BindingGroup|Sound|Validator|Manager$")


def non_visual(o):
    """Draws nothing: a controller, a model… An app's own object named like one (a shortcut
    manager) that holds a child is a container, and what it holds is the view."""
    return bool(NON_VISUAL.search(o.cls)) and not any(
        v.kind == "obj" for n, v in o.props.items() if n in ("child", "content"))


SPACE = [(4, "S1"), (8, "S2"), (12, "S3"), (16, "S4"), (20, "S5"), (24, "S6"), (32, "S8"), (40, "S10")]
# Properties a translation consumes or deliberately drops (porting.md → Properties).
HANDLED = {"tag", "accelerator", "content", "name", "id", "description", "spinning", "pop-on-escape", "can-pop", "animate-transitions", "visible-child-name", "visible-child", "transition-duration", "hhomogeneous",
           "vhomogeneous", "interpolate-size", "enable-transitions", "label", "title", "subtitle", "icon-name", "orientation", "spacing", "hexpand", "vexpand",
           "halign", "valign", "visible", "sensitive", "ellipsize", "wrap", "max-width-chars", "lines",
           "use-underline", "use-markup", "css-classes", "name", "child", "content", "active",
           "selected", "placeholder-text", "text", "reveal-child", "transition-type", "xalign",
           "yalign", "wrap-mode", "show-title", "title-widget", "content-width", "content-height",
           "default-widget", "focus-widget", "margin-start", "margin-end", "margin-top", "margin-bottom",
           "width-request", "height-request", "action-name", "action-target", "tooltip-text", "tooltip-markup",
           "accessible-role", "labelled-by", "can-shrink", "selectable", "activatable",
           "activates-default", "description", "heading", "body", "menu-model", "model",
           "pixel-size", "icon-size", "has-frame", "propagate-natural-height",
           "propagate-natural-width", "hscrollbar-policy", "vscrollbar-policy", "draw-value",
           "show-enable-switch", "expanded", "enable-expansion", "modal", "resizable",
           "default-width", "default-height", "search-mode-enabled", "key-capture-widget",
           "use-subtitle", "subtitle-lines", "title-lines", "homogeneous", "row-spacing",
           "column-spacing", "can-focus", "focusable", "focus-on-click", "always-show-image",
           "factory", "single-click-activate", "show-separators", "tab-behavior",
           "show-row-separators", "show-column-separators", "list-row", "hide-expander",
           "indent-for-depth", "indent-for-icon"}


# Properties that ask for something the Kit does not do, harmless when they turn it off.
OFF_IS_KIT = {"reorderable"}


def space(px):
    try:
        n = float(px)
    except (TypeError, ValueError):
        return None
    # On a tie the larger token wins: GNOME's 6 px becomes S2 (8), not S1 (4).
    return min(SPACE, key=lambda s: (abs(s[0] - n), -s[0]))[1]


class Port:
    def __init__(self, catalogue):
        self.by_gtk = {}
        for g in catalogue["groups"]:
            for item in g["items"]:
                for cls in re.findall(r"(?:Gtk|Adw)\.[A-Z]\w+", item["gtk"]):
                    self.by_gtk.setdefault(cls, item)
        self.names = {i["name"]: i for g in catalogue["groups"] for i in g["items"]}
        self.count = {"direct": 0, "edited": 0, "frame": 0, "wrapper": 0, "missing": 0, "app": 0, "menu": 0}
        self.missing = {}
        self.unhandled = {}
        self.strings = []
        self.serial = {}
        self.total = 0

    # Which catalogue piece a class is, by meaning for libadwaita (porting.md → Components).
    MEANING = {
        "Adw.ApplicationWindow": "App window", "Gtk.ApplicationWindow": "App window", "Adw.Window": "App window",
        "Adw.Dialog": "Dialog window", "Adw.PreferencesDialog": "Dialog window",
        "Adw.AlertDialog": "Alert", "Adw.MessageDialog": "Alert",
        "Adw.PreferencesPage": "Scroll region", "Adw.PreferencesGroup": "Group of rows",
        "Adw.ActionRow": "List row", "Adw.PreferencesRow": "List row", "Adw.SwitchRow": "Switch",
        "Adw.ComboRow": "Dropdown", "Adw.EntryRow": "Text field", "Adw.PasswordEntryRow": "Password field",
        "Adw.SpinRow": "Number field", "Adw.ExpanderRow": "Disclosure",
        "Adw.ViewSwitcher": "Segmented choice", "Adw.ViewSwitcherBar": "Segmented choice",
        "Adw.ToggleGroup": "Segmented choice", "Adw.ButtonContent": "Button", "Adw.ButtonRow": "Button",
        "Adw.SplitButton": "Menu button", "Adw.ViewStack": "Page deck", "Adw.ViewStackPage": "Page deck",
        "Gtk.StackPage": "Page deck", "Adw.NavigationView": "Navigation stack",
        "Adw.NavigationPage": "Navigation stack", "Adw.ToastOverlay": "Toast", "Adw.StatusPage": "Empty state",
        "Adw.Banner": "Inline feedback", "Adw.Spinner": "Spinner", "Adw.TabView": "Tabs", "Adw.TabBar": "Tabs",
        "Adw.TabOverview": "Tab overview", "Adw.TabButton": "Tab overview", "Gtk.Notebook": "Tabs",
        "Gtk.StackSwitcher": "Segmented choice", "Adw.OverlaySplitView": "Split view",
        "Adw.NavigationSplitView": "Split view", "Adw.WrapBox": "Wrapping group",
        "Adw.ShortcutsDialog": "Shortcuts", "Adw.AboutDialog": "About", "Adw.Avatar": "Avatar",
        "Gtk.Inscription": "Label", "Gtk.ListBoxRow": "List row", "Gtk.SearchBar": "Search field",
        "Gtk.ColumnViewColumn": "Table", "Gtk.TreeExpander": "Tree", "Gtk.PopoverMenu": "Menu and item",
        "Adw.MultiLayoutView": "Adaptive layout", "Adw.LayoutSlot": "Adaptive layout",
        "Adw.ShortcutsSection": "Shortcuts", "Adw.ShortcutsItem": "Shortcuts",
        "Gtk.ShortcutsWindow": "Shortcuts", "Gtk.ShortcutsSection": "Shortcuts",
        "Gtk.ShortcutsGroup": "Shortcuts", "Gtk.ShortcutsShortcut": "Shortcuts",
    }

    def piece(self, cls):
        name = self.MEANING.get(cls)
        if name:
            return self.names.get(name, {"name": name, "status": "missing"})
        return self.by_gtk.get(cls)

    # ------------------------------------------------------------ emitting

    def key(self, o, path):
        if o.id:
            return f"{path}/{o.id.replace('_', '-')}"
        # No id: the class and its place among its siblings keep the key unique and stable.
        self.serial[path] = self.serial.get(path, 0) + 1
        return f"{path}/{o.cls.split('.')[-1].lower()}-{self.serial[path]}"

    def text(self, o, name):
        v = o.props.get(name)
        if v is None:
            return None
        if v.kind == "tr":
            self.strings.append(v.text.replace("_", "", 1) if o.props.get("use-underline") else v.text)
            return json.dumps(v.text.replace("_", "", 1))
        if v.kind == "bind":
            return f"m.{field(v.text)}.clone()"
        if v.kind == "lit":
            return json.dumps(v.text)
        return None

    def note(self, o, clean):
        """Count the node; return the list of property names nothing here handles."""
        left = [p for p in o.props if p not in HANDLED
                and not (p in OFF_IS_KIT and (o.props[p].text or "").lower() == "false")]
        for p in left:
            self.unhandled[p] = self.unhandled.get(p, 0) + 1
        return left

    def control_setters(self, o):
        out = ""
        if o.props.get("hexpand", Value("lit", "")).text == "true":
            out += ".grow()"
        sens = o.props.get("sensitive")
        if sens is not None and sens.kind == "bind":
            out += f".enabled(m.{field(sens.text)})"
        elif sens is not None and sens.text == "false":
            out += ".enabled(false)"
        return out

    def stack_setters(self, o):
        out = ""
        gap = space(o.props["spacing"].text) if "spacing" in o.props else None
        if gap:
            out += f".gap(Space::{gap})"
        margins = [o.props[m].text for m in ("margin-top", "margin-start") if m in o.props]
        if margins and space(margins[0]):
            out += f".padding(Padding::all(Space::{space(margins[0])}))"
        if o.props.get("hexpand", Value("lit", "")).text == "true" or o.props.get("vexpand", Value("lit", "")).text == "true":
            out += ".grow()"
        # A box that sits at the end or centre of its parent: its children go there (porting.md).
        place = {"end": "End", "center": "Center"}.get((o.props.get("halign") or Value("lit", "")).text)
        if place:
            out += f".justify(Justify::{place})"
        return out

    def emit(self, o, path, depth):
        """The items this object becomes in its parent's children: code or `//` notes."""
        pad = "    " * depth
        key = self.key(o, path)
        below = key if o.id else path
        cls = o.cls
        kids = [c for slot, c in o.children if not non_visual(c)]
        for name in ("child", "content"):
            v = o.props.get(name)
            if v is not None and v.kind == "obj":
                kids.insert(0, v.obj)
        title = self.text(o, "title") or self.text(o, "label")
        if cls == "menu":
            self.count["menu"] += 1
            return [f'{pad}// menu "{o.id}" with {o.menu_items} items → nk::PopupMenu of nk::MenuItem (per-app menu model)']
        if cls.startswith("$") or not (cls.startswith("Gtk.") or cls.startswith("Adw.")):
            self.count["app"] += 1
            # What it holds is still the app's view: carried on, so a window wrapped in an app
            # widget (a shortcut manager, a drop target) is not lost from the sketch.
            return [f"{pad}// APP WIDGET {cls}: find the Kit piece that does its job (porting.md), else a Kit issue"] + \
                [x for k in kids for x in self.emit(k, below, depth)]
        if non_visual(o):
            return []
        if cls in FRAME:
            self.count["frame"] += 1
            return [f"{pad}// {cls}: drawn by the Kit's frame; the title goes in Page {{ title }}"]
        if cls in WRAPPERS:
            self.count["wrapper"] += 1
            return [x for k in kids for x in self.emit(k, below, depth)]
        if cls == "Gtk.TreeExpander":
            # The chevron and the indent are the table's (Table::opens); what it holds is the
            # first column's cell (TableSource::cell).
            self.count["wrapper"] += 1
            return [f"{pad}// Gtk.TreeExpander: drawn by nk::Table (opens); its child is TableSource::cell"] + \
                [x for k in kids for x in self.emit(k, below, depth)]
        if cls == "Adw.TabOverview":
            # The grid of every tab is the TabView's own, opened by the app (VIEW.md §30): what it
            # holds is laid out where it stands, with the TabView in it.
            self.count["wrapper"] += 1
            return [f"{pad}// Adw.TabOverview: .overview(nk::TabOverview::new(m.overview_open, \"tabs-overview\", \"Open tabs\")) "
                    f"on the nk::TabView below; the app closes it when a tab is chosen (VIEW.md §30)"] + \
                [x for k in kids for x in self.emit(k, below, depth)]
        if cls == "Adw.TabBar":
            # Its strip is part of nk::TabView, which the Adw.TabView beside it becomes.
            self.count["wrapper"] += 1
            return [f"{pad}// Adw.TabBar: the strip of nk::TabView (the Adw.TabView it shows)"]
        p = self.piece(cls)
        if p is None or p.get("status") != "view":
            name = p["name"] if p else "unmapped"
            self.count["missing"] += 1
            self.missing[f"{name} ({cls})"] = self.missing.get(f"{name} ({cls})", 0) + 1
            note = f"{pad}// MISSING {name} ({cls}): a Kit issue, never a stand-in; its content follows"
            return [note] + [x for k in kids for x in self.emit(k, below, depth)]
        left = self.note(o, True)
        self.count["edited" if left else "direct"] += 1
        self.below = below
        code = self.widget(o, cls, key, kids, title, depth)
        tip = self.tooltip(o)
        if tip:
            code = with_setter(code, f".tooltip({tip})")
        if left:
            code += f"  /* TODO {', '.join(left)} */"
        return [f"{pad}{code}"]

    def tooltip(self, o):
        """`tooltip-text` is `Node::tooltip`; `tooltip-markup` too, its markup dropped (a
        tooltip is plain text in the Kit, VIEW.md §27)."""
        tip = self.text(o, "tooltip-text")
        if tip is None and "tooltip-markup" in o.props:
            tip = self.text(o, "tooltip-markup")
            if tip is not None and not tip.startswith("m."):
                tip = json.dumps(re.sub(r"<[^>]+>", "", json.loads(tip)))
        return tip

    def deck(self, o, key, kids, depth):
        """A stack becomes a page deck: the page on show is built, the others are lazy."""
        shown = f"m.{field(key.split('/')[-1])}_page"
        pad = "    " * (depth + 1)
        pages = []
        for n, kid in enumerate(kids, 1):
            child = kid
            name = kid.id or f"page-{n}"
            if kid.cls.endswith("StackPage"):
                self.count["wrapper"] += 1
                v = kid.props.get("name")
                name = v.text if v is not None and v.kind in ("lit", "tr") else name
                v = kid.props.get("child")
                child = v.obj if v is not None and v.kind == "obj" else None
            body = [x for x in self.emit(child, key, depth + 2)] if child else []
            code = [x for x in body if not x.lstrip().startswith("//")]
            notes = [x for x in body if x.lstrip().startswith("//")]
            pages += notes
            n = json.dumps(name)
            if code:
                pages.append(f"{pad}if {shown} == {n} {{\n{pad}    nk::DeckPage::new({n}, {code[0].strip()})\n"
                             f"{pad}}} else {{\n{pad}    nk::DeckPage::lazy({n})\n{pad}}},")
            else:
                pages.append(f"{pad}nk::DeckPage::lazy({n}),  // its content is missing above")
        body = "\n".join(pages)
        return (f"nk::PageDeck::new({json.dumps(key)}, {shown}.clone(), vec![\n{body}\n"
                + "    " * depth + "])")

    def tabs(self, o, key, depth):
        """A notebook becomes a tab view: each page a tab titled by its tab label, the one
        shown built and the others lazy. A notebook's tabs do not close."""
        shown = f"m.{field(key.split('/')[-1])}_tab"
        pad = "    " * (depth + 1)
        pages, action_widget = [], None
        for slot, kid in o.children:
            if NON_VISUAL.search(kid.cls):
                continue
            if slot == "tab":
                # The label of the page before it.
                if pages:
                    t = self.text(kid, "label")
                    if t:
                        pages[-1][1] = t
                continue
            if slot in ("action-start", "action-end"):
                action_widget = kid
                continue
            pages.append([kid, None])
        tabs = []
        for n, (kid, t) in enumerate(pages, 1):
            name = json.dumps(kid.id or f"page-{n}")
            t = t or name
            body = self.emit(kid, key, depth + 2)
            code = [x for x in body if not x.lstrip().startswith("//")]
            tabs += [x for x in body if x.lstrip().startswith("//")]
            if code:
                tabs.append(f"{pad}if {shown} == {name} {{\n{pad}    nk::Tab::new({name}, {t}, {code[0].strip()})\n"
                            f"{pad}}} else {{\n{pad}    nk::Tab::lazy({name}, {t})\n{pad}}},")
            else:
                tabs.append(f"{pad}nk::Tab::lazy({name}, {t}),  // its content is missing above")
        if action_widget is not None:
            tabs.insert(0, f"{pad}// the notebook's action widget: put it beside the view, not in the strip")
        body = "\n".join(tabs)
        return (f"nk::TabView::new({json.dumps(key)}, String::new() /* what a reader calls the strip */, vec![\n{body}\n"
                + "    " * depth + f"], {shown}.clone(), {json.dumps(key.split('/')[-1] + '-choose')})")

    def shortcuts(self, o, depth):
        """`Adw.ShortcutsDialog` (and GTK's older `Gtk.ShortcutsWindow`, whose groups are
        sections here) → the sections an app hands `nk::ShortcutsDialog` (VIEW.md §29). An item
        named by its action rather than its keys takes the app's accelerator for that action.
        Each section and item is counted as translated."""
        pad = "    " * (depth + 1)
        def sections(x):
            for _, c in x.children:
                if c.cls in ("Adw.ShortcutsSection", "Gtk.ShortcutsGroup"):
                    yield c
                elif c.cls == "Gtk.ShortcutsSection":
                    yield from sections(c)
        out = []
        for sec in sections(o):
            self.count["direct"] += 1
            items = []
            for _, it in sec.children:
                if it.cls not in ("Adw.ShortcutsItem", "Gtk.ShortcutsShortcut"):
                    continue
                self.count["direct"] += 1
                accel = it.props.get("accelerator")
                act = it.props.get("action-name")
                keys = json.dumps(accel.text) if accel else \
                    f"m.accelerator({json.dumps(act.text if act else '')})"
                sub = self.text(it, "subtitle")
                items.append(f"{pad}    nk::Shortcut::new({self.text(it, 'title') or json.dumps('')}, {keys})"
                             + (f".subtitle({sub})" if sub else "") + ",")
            out.append(f"{pad}nk::ShortcutsSection::new({self.text(sec, 'title') or json.dumps('')}, vec![\n"
                       + "\n".join(items) + f"\n{pad}]),")
        return ("/* shown with .show(host, window, launcher, updates, page) when asked: VIEW.md §29 */ "
                "nk::ShortcutsDialog::new(vec![\n" + "\n".join(out) + "\n" + "    " * depth + "])")

    def navigation(self, o, key, kids, depth):
        """A navigation view becomes a stack over a path the app holds: each page it declares
        is a match arm, built when on top and lazy under it."""
        path = f"m.{field(key.split('/')[-1])}_path"
        pad = "    " * (depth + 2)
        arms = []
        for n, kid in enumerate(kids, 1):
            child = kid
            name = kid.id or f"page-{n}"
            title = None
            if kid.cls == "Adw.NavigationPage":
                self.count["wrapper"] += 1
                v = kid.props.get("tag")
                name = v.text if v is not None and v.kind == "lit" else name
                title = self.text(kid, "title")
                v = kid.props.get("child")
                child = v.obj if v is not None and v.kind == "obj" else None
                child = child or next((c for s, c in kid.children if not NON_VISUAL.search(c.cls)), None)
            body = self.emit(child, key, depth + 3) if child else []
            code = [x for x in body if not x.lstrip().startswith("//")]
            arms += [x for x in body if x.lstrip().startswith("//")]
            n = json.dumps(name)
            t = title or json.dumps(name)
            built = f"nk::NavPage::new({n}, {t}, {code[0].strip()})" if code else \
                f"nk::NavPage::lazy({n}, {t})  // its content is missing above"
            arms.append(f"{pad}{n} if top => {built},\n{pad}{n} => nk::NavPage::lazy({n}, {t}),")
        arms.append(f"{pad}_ => unreachable!(\"a key the app never pushes\"),")
        inner = "    " * (depth + 1)
        return (f"nk::NavigationStack::new({json.dumps(key)}, {path}.iter().enumerate().map(|(i, k)| {{\n"
                f"{inner}let top = i + 1 == {path}.len();\n{inner}match k.as_str() {{\n"
                + "\n".join(arms) + f"\n{inner}}}\n" + "    " * depth + "}).collect())")

    def table(self, o, key, depth):
        """A column view becomes a table over rows the app holds in their current order: its
        columns by id and title, sortable where they have a sorter, a tree when its model is
        a tree list (VIEW.md §25)."""
        f = field(key.split("/")[-1])
        pad = "    " * (depth + 2)
        columns, sorts = [], "notify::sorter" in [s for s, _ in o.signals]
        for slot, c in o.children:
            if c.cls != "Gtk.ColumnViewColumn":
                continue
            self.count["wrapper"] += 1
            title = self.text(c, "title") or json.dumps("")
            col = f"nk::TableColumn::new({json.dumps((c.id or f'column-{len(columns) + 1}').replace('_', '-'))}, {title})"
            fixed = c.props.get("fixed-width")
            if fixed is not None and fixed.kind == "lit" and fixed.text not in ("-1", ""):
                col += f".width({float(fixed.text)})"
            if "sorter" in c.props:
                col += ".sortable()"
                sorts = True
            columns.append(f"{pad}{col},")
        def tree(x):
            return x.cls == "Gtk.TreeListModel" or any(tree(v.obj) for v in x.props.values() if v.kind == "obj") \
                or any(tree(k) for _, k in x.children)
        code = (f"nk::Table::new({json.dumps(key)}, {json.dumps(o.id or '')}, \"{f}-choose\", &m.{f}_rows, "
                f"m.{f}_keys(), row_height, m.{f}_chosen.as_ref())\n" + "    " * (depth + 1)
                + ".columns(vec![\n" + "\n".join(columns) + "\n" + "    " * (depth + 1) + "])")
        if sorts:
            code += f"\n{'    ' * (depth + 1)}.sort(m.{f}_sort.clone(), \"{f}-sort\")"
        if tree(o):
            code += f"\n{'    ' * (depth + 1)}.opens(\"{f}-open\")"
        activate = next((h.lstrip("$") for s, h in o.signals if s == "activate"), None)
        if activate:
            code += f"\n{'    ' * (depth + 1)}.activate({json.dumps(activate)})"
        return code

    def children_vec(self, kids, key, depth):
        below = self.below
        inner = [x for k in kids for x in self.emit(k, below, depth + 1)]
        if not inner:
            return "vec![]"
        lines = []
        for x in inner:
            lines.append(x if x.lstrip().startswith("//") else with_setter(x, ".into(),"))
        return "vec![\n" + "\n".join(lines) + "\n" + "    " * depth + "]"

    def widget(self, o, cls, key, kids, title, depth):
        k = json.dumps(key)
        style = "body"
        action = (o.props.get("action-name") or Value("lit", "")).text.split(".")[-1] or \
            next((h.lstrip("$") for s, h in o.signals if s in ("clicked", "activate", "toggled")), key)
        action = json.dumps(action)
        if cls in ("Gtk.Box",):
            kind = "Row" if (o.props.get("orientation") or Value("lit", "")).text == "horizontal" else "Column"
            if "orientation" not in o.props:
                kind = "Row"  # GtkBox defaults to horizontal
            return f"nk::{kind}::new({k}, {self.children_vec(kids, key, depth)}){self.stack_setters(o)}"
        if cls in ("Gtk.CenterBox",):
            return f"nk::Row::new({k}, {self.children_vec(kids, key, depth)}).justify(Justify::Center)"
        if cls in ("Gtk.Grid",):
            return f"nk::Column::new({k}, {self.children_vec(kids, key, depth)})  // Gtk.Grid: place cells with nk::Grid"
        if cls in ("Gtk.Label", "Gtk.Inscription"):
            lines = ".lines(3)" if o.props.get("wrap", Value("lit", "")).text == "true" else ""
            return f"nk::Label::new({k}, {title or 'String::new()'}, {style}.clone()){lines}"
        if cls in ("Gtk.Image",):
            return f'nk::Image::new({k}, "nd-…" /* {o.props.get("icon-name", Value("lit", "")).text}: its nd- name */, 16.0)'
        if cls in ("Gtk.DrawingArea",):
            # Its draw func becomes the painter: the Cairo calls, in nk-render's, from f.origin.
            w = o.props.get("content-width", Value("lit", "")).text or "100"
            h = o.props.get("content-height", Value("lit", "")).text or "100"
            return (f"nk::Slot::painted({k}, String::new() /* what a reader calls it */, ({float(w)}, {float(h)}), "
                    f"|c, f| {{ /* the draw func, with nk-render (c.rect, c.polyline, c.arc…) from f.origin */ }})"
                    + (".grow()" if any(o.props.get(p, Value("lit", "")).text == "true" for p in ("hexpand", "vexpand")) else ""))
        if cls in ("Gtk.Picture",):
            return f"nk::Picture::new({k}, m.picture.clone())  // the raster the app supplies"
        if cls in ("Gtk.Button", "Adw.ButtonContent", "Adw.ButtonRow", "Gtk.ToggleButton", "Gtk.LinkButton"):
            return f"nk::Button::new({k}, {title or json.dumps('')}, {action}, {style}.clone()){self.control_setters(o)}"
        if cls in ("Gtk.MenuButton", "Adw.SplitButton"):
            return f'nk::MenuButton::new({k}, {title or json.dumps("Menu")}, {action}, "nd-…", m.{field(key.split('/')[-1])}_items.clone())'
        if cls in ("Gtk.Switch",):
            return f"nk::Switch::new({k}, {title or json.dumps('')}, {action}, m.{field(key.split('/')[-1])})"
        if cls in ("Gtk.CheckButton",):
            return f"nk::CheckButton::new({k}, {title or json.dumps('')}, {action}, m.{field(key.split('/')[-1])})"
        if cls in ("Gtk.Entry", "Gtk.Text", "Gtk.EditableLabel"):
            return f"nk::Entry::new({k}, {title or json.dumps('')}, {json.dumps(field(key.split('/')[-1]))}, m.{field(key.split('/')[-1])}.clone())"
        if cls in ("Gtk.PasswordEntry",):
            return f"nk::PasswordEntry::new({k}, {title or json.dumps('')}, {json.dumps(field(key.split('/')[-1]))})"
        if cls in ("Gtk.SearchEntry", "Gtk.SearchBar"):
            return f'nk::SearchEntry::new({k}, {title or json.dumps("Search")}, {json.dumps(field(key.split('/')[-1]))}, m.{field(key.split('/')[-1])}.clone(), "Clear")'
        if cls in ("Gtk.DropDown",):
            return f"nk::DropDown::new({k}, {title or json.dumps('')}, {action}, m.{field(key.split('/')[-1])}_options.clone(), m.{field(key.split('/')[-1])})"
        if cls in ("Gtk.Scale",):
            return f"nk::Slider::new({k}, …)  // Gtk.Scale: see nk::Slider in the gallery"
        if cls in ("Gtk.ScrolledWindow", "Adw.PreferencesPage"):
            return f"nk::Scroll::new({k}, nk::Column::new({json.dumps(key + '/rows')}, {self.children_vec(kids, key, depth)}).gap(Space::S4))"
        if cls in ("Gtk.Revealer",):
            open_ = self.text(o, "reveal-child") or f"m.{field(key.split('/')[-1])}_open"
            open_ = open_.replace(".clone()", "")
            return f"nk::Revealer::new({k}, {open_}, nk::Column::new({json.dumps(key + '/c')}, {self.children_vec(kids, key, depth)}))"
        if cls in ("Gtk.Overlay",):
            return f"nk::Overlay::new({k}, nk::Column::new({json.dumps(key + '/base')}, {self.children_vec(kids, key, depth)}))  // layers: .layer(…)"
        if cls in ("Gtk.Expander", "Adw.ExpanderRow"):
            return f"nk::Expander::new({k}, {title or json.dumps('')}, {action})  // child: .child(…)"
        if cls in ("Adw.PreferencesGroup", "Gtk.ListBox"):
            rows = self.children_vec(kids, key, depth)
            return f"nk::Group::new({k}, nk::Column::new({json.dumps(key + '/rows')}, {rows}))"
        if cls in ("Adw.ActionRow", "Adw.PreferencesRow", "Gtk.ListBoxRow"):
            sub = self.text(o, "subtitle")
            row = f"nk::ListRow::new({k}, {title or json.dumps('')}, {style}.clone())"
            if sub:
                row += f".subtitle({sub}, small.clone())"
            suffix = [c for s, c in o.children if s in ("suffix", None) and not NON_VISUAL.search(c.cls)]
            if suffix:
                inner = [x for x in self.emit(suffix[0], key, depth + 1) if not x.lstrip().startswith("//")]
                if len(inner) == 1:
                    row += f".trailing(\n{inner[0]})"
            return row
        if cls in ("Adw.SwitchRow",):
            return (f"nk::ListRow::new({k}, {title or json.dumps('')}, {style}.clone())"
                    f".trailing(nk::Switch::new({json.dumps(key + '/switch')}, {title or json.dumps('')}, {action}, m.{field(key.split('/')[-1])}))")
        if cls in ("Adw.ComboRow",):
            return (f"nk::ListRow::new({k}, {title or json.dumps('')}, {style}.clone())"
                    f".trailing(nk::DropDown::new({json.dumps(key + '/choice')}, {title or json.dumps('')}, {action}, m.{field(key.split('/')[-1])}_options.clone(), m.{field(key.split('/')[-1])}))")
        if cls in ("Adw.EntryRow",):
            return f"nk::Entry::new({k}, {title or json.dumps('')}, {json.dumps(field(key.split('/')[-1]))}, m.{field(key.split('/')[-1])}.clone())"
        if cls in ("Adw.PasswordEntryRow",):
            return f"nk::PasswordEntry::new({k}, {title or json.dumps('')}, {json.dumps(field(key.split('/')[-1]))})"
        if cls in ("Gtk.Stack", "Adw.ViewStack"):
            return self.deck(o, key, kids, depth)
        if cls in ("Gtk.ShortcutLabel",):
            accel = o.props.get("accelerator")
            return (f"nk::ShortcutHint::new({k}, {json.dumps(accel.text) if accel else 'm.accelerator'}, "
                    f"small.clone())")
        if cls in ("Adw.ShortcutsDialog", "Gtk.ShortcutsWindow"):
            return self.shortcuts(o, depth)
        if cls in ("Gtk.Notebook",):
            return self.tabs(o, key, depth)
        if cls in ("Adw.TabButton",):
            # Opens the overview: the app toggles it, and gives the number of tabs.
            return (f"nk::TabButton::new({k}, {title or json.dumps('View open tabs')}, "
                    f"m.tabs.len() /* the tabs open */, \"tabs-overview\")")
        if cls in ("Adw.TabView",):
            # Its pages are added in code: the app holds which are open and which shows.
            f = field(key.split('/')[-1])
            return (f"nk::TabView::new({k}, {title or json.dumps('')} /* what a reader calls the strip */, "
                    f"m.{f}_tabs.iter().map(|t| if t.key == m.{f}_tab {{ nk::Tab::new(&t.key, &t.title, /* its page */) }} "
                    f"else {{ nk::Tab::lazy(&t.key, &t.title) }}).collect(), m.{f}_tab.clone(), \"{key.split('/')[-1]}-choose\")"
                    f".close(\"{key.split('/')[-1]}-close\", \"Close\")")
        if cls in ("Adw.NavigationView",):
            return self.navigation(o, key, kids, depth)
        if cls in ("Adw.MultiLayoutView",):
            # Each Adw.Layout is a form; a slot is filled with the child of that name, with the
            # same key in every form, so it keeps its state across a width (VIEW.md §24).
            layouts = [c for s, c in o.children if c.cls == "Adw.Layout"]
            saved = getattr(self, "slots", {})
            saved_base = getattr(self, "slot_base", key)
            self.slots = {**saved, **{s: c for s, c in o.children if s}}
            self.slot_base = key
            forms = []
            for lay in layouts:
                v = lay.props.get("content")
                content = v.obj if v is not None and v.kind == "obj" else \
                    next((c for s, c in lay.children if not NON_VISUAL.search(c.cls)), None)
                self.count["wrapper"] += 1
                code = [x for x in self.emit(content, key, depth + 1) if not x.lstrip().startswith("//")] if content else []
                name = lay.props.get("name", Value("lit", "")).text
                forms.append((name, code[0].strip() if code else f"nk::Spacer::new({json.dumps(key + '/' + (name or 'form'))})"))
            self.slots, self.slot_base = saved, saved_base
            if not forms:
                return f"nk::Spacer::new({k})  // Adw.MultiLayoutView with no layout"
            names = ", ".join(n or "?" for n, _ in forms)
            code = (f"// layouts {names}: its Adw.Breakpoints pick one by width; nk::Adaptive picks by the\n"
                    + "    " * depth + "// tokens' width classes: give each form the class its breakpoint meant\n"
                    + "    " * depth + f"nk::Adaptive::new({k}, {forms[0][1]})")
            for (_, form), setter in zip(forms[1:], ("expanded", "medium")):
                code += f"\n{'    ' * (depth + 1)}.{setter}({form})"
            return code
        if cls in ("Adw.LayoutSlot",):
            name = self.text(o, "id") or ""
            target = getattr(self, "slots", {}).get(name.strip('"'))
            # Keyed under the view, not the slot, so every form names it the same.
            base = getattr(self, "slot_base", key)
            inner = [x for x in self.emit(target, base, depth) if not x.lstrip().startswith("//")] if target else []
            return inner[0].strip() if inner else f"nk::Spacer::new({k})  // Adw.LayoutSlot {name}: no child of that name"
        if cls in ("Adw.ToastOverlay",):
            child = kids[0] if kids else None
            inner = [x for x in self.emit(child, key, depth + 1) if not x.lstrip().startswith("//")] if child else []
            base = inner[0].strip() if inner else f"nk::Spacer::new({json.dumps(key + '/content')})"
            return (f"nk::ToastOverlay::new({k}, {base}, m.{field(key.split('/')[-1])}_toast.clone())"
                    f"  // the toast on show: nk::Toast::new(id, title, style, dismiss, close)")
        if cls in ("Gtk.Spinner", "Adw.Spinner"):
            # Gtk.Spinner is 16 px unless sized; Adw.Spinner fills what it is given, 32 is its usual.
            size = "16.0" if cls == "Gtk.Spinner" else "32.0"
            return f"nk::Spinner::new({k}, {size})  // shown while the work runs: leave it out of the tree after"
        if cls in ("Adw.StatusPage",):
            icon = o.props.get("icon-name", Value("lit", "")).text
            code = f'nk::EmptyState::new({k}, "nd-…" /* {icon}: its nd- name */, {title or json.dumps('')}, {style}.clone())'
            desc = self.text(o, "description")
            if desc:
                code += f"\n{'    ' * (depth + 1)}.description({desc}, {style}.clone())"
            child = kids[0] if kids else None
            if child:
                inner = [x for x in self.emit(child, key, depth + 1) if not x.lstrip().startswith("//")]
                if inner:
                    code += f"\n{'    ' * (depth + 1)}.child({inner[0].strip()})"
            return code
        if cls in ("Adw.ViewSwitcher", "Adw.ViewSwitcherBar", "Adw.ToggleGroup", "Gtk.StackSwitcher"):
            return f"nk::Segmented::new({k}, {title or json.dumps('')}, {action}, m.{field(key.split('/')[-1])}_options.clone(), m.{field(key.split('/')[-1])})"
        if cls in ("Adw.ApplicationWindow", "Adw.Window", "Gtk.ApplicationWindow", "Gtk.Window"):
            return f"// window: nk::run_simple_window / nk::Window, nk::WindowContent {{ title: {title or json.dumps('')}.into(), content: … }}\n" + \
                "    " * depth + f"nk::Column::new({k}, {self.children_vec(kids, key, depth)})"
        if cls in ("Adw.Dialog", "Adw.PreferencesDialog"):
            return f"// dialog {title or ''}: nk::Dialog with this content\n" + \
                "    " * depth + f"nk::Column::new({k}, {self.children_vec(kids, key, depth)}).gap(Space::S4)"
        if cls in ("Adw.AlertDialog", "Adw.MessageDialog"):
            return f"// nk::Alert: heading {self.text(o, 'heading')}, body {self.text(o, 'body')}\n" + \
                "    " * depth + f"nk::Spacer::new({k})"
        if cls == "Gtk.ColumnView":
            return self.table(o, key, depth)
        if cls in ("Gtk.ListView", "Gtk.GridView"):
            return f"// {cls}: nk::ListView / nk::Grid over a ListSource built from the app's model\n" + \
                "    " * depth + f"nk::Spacer::new({k})"
        if cls in ("Gtk.PopoverMenu",):
            return f"// popup menu: nk::PopupMenu of nk::MenuItem\n" + "    " * depth + f"nk::Spacer::new({k})"
        return f"nk::Spacer::new({k})  // {cls}: in the Kit ({self.piece(cls)['name']}), translate by hand"


def with_setter(code, setter):
    """`setter` after the expression `code` ends with, before a note on its last line."""
    lines = code.split("\n")
    at = lines[-1].find("  //")
    lines[-1] = lines[-1][:at] + setter + lines[-1][at:] if at >= 0 else lines[-1] + setter
    return "\n".join(lines)


def field(s):
    s = re.sub(r"[^A-Za-z0-9]+", "_", s).strip("_").lower()
    return s or "value"


def visual_objects(o):
    if o.cls != "menu" and non_visual(o):
        return 0
    n = 1
    for _, c in o.children:
        n += visual_objects(c)
    for v in o.props.values():
        if v.kind == "obj":
            n += visual_objects(v.obj)
    return n


def translate(path, port):
    tops = read_blp(path) if path.endswith(".blp") else read_ui(path)
    port.total += sum(visual_objects(t) for t in tops)
    base = os.path.splitext(os.path.basename(path))[0]
    out = [f"// {os.path.basename(path)} → Nidara Kit (ui2nk prototype, #1275)\n"
           "// body = look.types.style(Type::Body, Weight::Regular); small = Type::Small"]
    for i, top in enumerate(tops):
        if NON_VISUAL.search(top.cls):
            continue
        name = field(top.id or (base if i == 0 else f"{base}_{i}"))
        items = port.emit(top, field(base).replace("_", "-"), 1)
        if not items:
            continue
        code = "\n".join(items)
        out.append(f"fn {name}(m: &Model, body: &TextStyle, small: &TextStyle) -> Node {{\n{code}\n    .into()\n}}")
    return "\n\n".join(out)


def main(argv):
    report = "--report" in argv
    as_json = "--json" in argv
    files = [a for a in argv if not a.startswith("--")]
    if not files:
        print(__doc__)
        return 2
    port = Port(json.load(open(CATALOGUE, encoding="utf-8")))
    for path in files:
        code = translate(path, port)
        if not (report or as_json):
            print(code)
            print()
    c = port.count
    visual = c["direct"] + c["edited"] + c["missing"]
    c["not_descended"] = max(0, port.total - sum(c.values()))
    summary = {
        "files": len(files),
        "nodes": dict(c),
        "kit_nodes": visual,
        "translated_untouched": c["direct"],
        "translated_untouched_share": round(c["direct"] / visual, 3) if visual else None,
        "translated_with_todo": c["edited"],
        "missing": dict(sorted(port.missing.items(), key=lambda kv: -kv[1])),
        "unhandled_properties": dict(sorted(port.unhandled.items(), key=lambda kv: -kv[1])),
        "translatable_strings": len(port.strings),
    }
    if as_json:
        print(json.dumps(summary, indent=2, ensure_ascii=False))
    elif report:
        share = summary["translated_untouched_share"]
        print(f"files {len(files)}; nodes the Kit must express {visual}: "
              f"untouched {c['direct']} ({share:.0%}), with a TODO {c['edited']}, missing {c['missing']}")
        print(f"also: frame {c['frame']}, wrappers dropped {c['wrapper']}, app widgets {c['app']}, menus {c['menu']}, "
              f"inside a translated piece and not descended {c['not_descended']} (of {port.total} visual objects), "
              f"translatable strings {len(port.strings)}")
        print("missing:", ", ".join(f"{k} ×{v}" for k, v in list(summary["missing"].items())[:12]))
        print("unhandled properties:", ", ".join(f"{k} ×{v}" for k, v in list(summary["unhandled_properties"].items())[:12]))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
