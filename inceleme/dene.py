import sys, time, gi
gi.require_version('Gtk', '3.0'); gi.require_version('WebKit2', '4.1')
from gi.repository import Gtk, GLib, WebKit2
url, sure = sys.argv[1], int(sys.argv[2])
w = Gtk.Window(); w.set_default_size(1280, 900); v = WebKit2.WebView(); w.add(v)
s = v.get_settings(); s.set_enable_webgl(True); s.set_hardware_acceleration_policy(WebKit2.HardwareAccelerationPolicy.ALWAYS)
bas = time.time(); coktu = []
def bitti(_, neden):
    coktu.append(time.time() - bas); print(f'COKTU {coktu[-1]:.0f}. sn neden={neden.value_nick} kare={v.get_title()}', flush=True); v.load_uri(url)
v.connect('web-process-terminated', bitti); w.show_all(); v.load_uri(url)
GLib.timeout_add_seconds(sure, Gtk.main_quit); Gtk.main()
print(f'SONUC surum={WebKit2.get_major_version()}.{WebKit2.get_minor_version()}.{WebKit2.get_micro_version()} sure={sure} cokme={len(coktu)} son_kare={v.get_title()}', flush=True)
