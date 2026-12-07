"""Drive the Hearth Engine editor from Python (the editor's link: the same one Claude and Hearth's tools use).

    from hearth_editor import Editor
    ed = Editor()                       # the project in HEARTH_PROJECT, or this folder
    print(ed.level())                   # the open level, as JSON text
    ed.place(model="trees/oak.glb", x=10, y=4)
    ed.screenshot(file="shot.png")
    ed.part_write(name="door", code=open("door.rs").read())   # a live part: built and swapped in while playing
    print(ed.parts())                   # how each part's build went, and what parts said

Each call is one of the editor's ops (level, open_level, save_level, play, stop, open_tool, selection, find, select,
place, move, keep, console, screenshot, parts, part_write, drive), with its fields as keyword arguments. A refused call raises EditorError with the
editor's reason. The editor writes this file next to its session (user/ClaudeBridge) whenever a project is open, and
"Run a Python script" in the editor puts that folder on the path.
"""
import itertools
import json
import os
import socket


class EditorError(RuntimeError):
    pass


class Editor:
    def __init__(self, project=None, timeout=70):
        project = project or os.environ.get("HEARTH_PROJECT") or os.getcwd()
        session = os.path.join(project, "user", "ClaudeBridge", "session.json")
        try:
            with open(session) as f:
                s = json.load(f)
        except OSError:
            raise EditorError("the editor isn't open on " + project + " (no " + session + ")")
        self.token = s["token"]
        self.sock = socket.create_connection(("127.0.0.1", int(s["port"])), timeout=timeout)
        self.file = self.sock.makefile("rw", encoding="utf-8", newline="\n")
        self.ids = itertools.count(1)

    def call(self, op, **fields):
        request = dict(fields, op=op, token=self.token, id=next(self.ids))
        self.file.write(json.dumps(request) + "\n")
        self.file.flush()
        line = self.file.readline()
        if not line:
            raise EditorError("the editor closed the link")
        reply = json.loads(line)
        if not reply.get("ok"):
            raise EditorError(reply.get("error") or "the editor said no")
        return reply.get("output")

    def __getattr__(self, op):
        if op.startswith("_"):
            raise AttributeError(op)
        return lambda **fields: self.call(op, **fields)

    def close(self):
        try:
            self.file.close()
            self.sock.close()
        except OSError:
            pass

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()
