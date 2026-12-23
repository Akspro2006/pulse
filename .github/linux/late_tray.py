#!/usr/bin/env python3
"""A desktop whose tray starts six seconds after Pulse does (GitHub Actions): Pulse's icon must
still turn up in it. Usage: late_tray.py <pulse program>, inside dbus-run-session and an X server."""
import subprocess
import sys
import time

from gi.repository import Gio, GLib

XML = """<node><interface name="org.kde.StatusNotifierWatcher">
<method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
<method name="RegisterStatusNotifierHost"><arg type="s" direction="in"/></method>
<property name="RegisteredStatusNotifierItems" type="as" access="read"/>
<property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
<property name="ProtocolVersion" type="i" access="read"/>
</interface></node>"""
loop = GLib.MainLoop()
items = []


def call(_c, _sender, _path, _iface, method, args, reply):
    if method == "RegisterStatusNotifierItem":
        items.append(args.unpack()[0])
        GLib.timeout_add(500, loop.quit)
    reply.return_value(None)


def get(_c, _sender, _path, _iface, name):
    return {
        "RegisteredStatusNotifierItems": GLib.Variant("as", items),
        "IsStatusNotifierHostRegistered": GLib.Variant("b", True),
        "ProtocolVersion": GLib.Variant("i", 0),
    }[name]


pulse = subprocess.Popen([sys.argv[1], "--tray"])
time.sleep(6)
assert pulse.poll() is None, "Pulse ended"
info = Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0]
Gio.bus_own_name(
    Gio.BusType.SESSION,
    "org.kde.StatusNotifierWatcher",
    Gio.BusNameOwnerFlags.NONE,
    lambda c, _n: c.register_object("/StatusNotifierWatcher", info, call, get, None),
    None,
    None,
)
GLib.timeout_add_seconds(20, loop.quit)
loop.run()
pulse.terminate()
print("icons in the tray:", items)
sys.exit(0 if items else 1)
