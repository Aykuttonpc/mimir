import gi
gi.require_version('Gtk', '3.0'); gi.require_version('WebKit2', '4.1')
from gi.repository import Gtk, GLib, Gio, WebKit2
print('surum', WebKit2.get_major_version(), WebKit2.get_minor_version(), WebKit2.get_micro_version(), flush=True)
KOD = '''<!doctype html><meta charset="utf-8"><body><script>
const m = window.MediaSource; const c = document.createElement('video');
const t = (x) => m ? m.isTypeSupported(x) : 'MSE yok';
const yaz = [ 'opus ' + t('audio/webm; codecs="opus"'), 'vp9 ' + t('video/webm; codecs="vp9"'), 'h264 ' + t('video/mp4; codecs="avc1.42E01E"'), 'aac ' + t('audio/mp4; codecs="mp4a.40.2"') ];
const de = (x) => window.webkit.messageHandlers.de.postMessage(x);
de(yaz.join(' | '));
addEventListener('message', (e) => typeof e.data === 'string' && de(e.data.slice(0, 80)));
const f = document.createElement('iframe'); f.allow = 'autoplay; encrypted-media'; f.width = 420; f.height = 260;
f.src = 'http://127.0.0.1:8000/inceleme/calar.html?v=VIDEO'; document.body.append(f);
</script>'''
for video in ('aqz-KE-bpKQ', 'jfKfPfyJRdk', 'dQw4w9WgXcQ'):
    print('== video', video, flush=True)
    ctx = WebKit2.WebContext.new_ephemeral()
    def ver(r, video=video):
        b = KOD.replace('VIDEO', video).encode()
        r.finish(Gio.MemoryInputStream.new_from_bytes(GLib.Bytes.new(b)), len(b), 'text/html')
    ctx.register_uri_scheme('tauri', ver)
    um = WebKit2.UserContentManager(); um.register_script_message_handler('de')
    um.connect('script-message-received::de', lambda _, r: print('  ', r.get_js_value().to_string(), flush=True))
    pol = WebKit2.WebsitePolicies(autoplay=WebKit2.AutoplayPolicy.ALLOW)
    v = WebKit2.WebView(web_context=ctx, user_content_manager=um, website_policies=pol)
    w = Gtk.Window(); w.set_default_size(800, 600); w.add(v); w.show_all(); v.load_uri('tauri://localhost/')
    GLib.timeout_add_seconds(28, Gtk.main_quit); Gtk.main(); w.destroy()
