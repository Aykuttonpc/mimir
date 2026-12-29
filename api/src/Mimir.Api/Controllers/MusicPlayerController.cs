using System.Security.Cryptography;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;

namespace Mimir.Api.Controllers;

/// <summary>
/// PC uygulamasının içine gömdüğü YouTube oynatıcısı (docs/adr/038). YouTube, https adresi olmayan sayfada çalmaz;
/// Google'ın betiği de uygulamanın kendi sayfasına alınmaz.
/// </summary>
[ApiController]
[AllowAnonymous]
public class MusicPlayerController(IWebHostEnvironment env) : ControllerBase
{
    [HttpGet("/muzik")]
    public ContentResult Page()
    {
        var nonce = Convert.ToHexString(RandomNumberGenerator.GetBytes(16));
        var parents = "tauri: http://tauri.localhost" + (env.IsDevelopment() ? " http://127.0.0.1:*" : "");
        Response.Headers.ContentSecurityPolicy = $"default-src 'none'; script-src 'nonce-{nonce}' https://www.youtube.com; style-src 'nonce-{nonce}'; " +
            $"frame-src https://www.youtube-nocookie.com; base-uri 'none'; form-action 'none'; frame-ancestors {parents}";
        Response.Headers["Referrer-Policy"] = "strict-origin-when-cross-origin";
        return Content(Html.Replace("{nonce}", nonce), "text/html; charset=utf-8");
    }

    private const string Html = """
        <!doctype html>
        <html lang="tr"><head><meta charset="utf-8"><title>Müzik</title>
        <style nonce="{nonce}">html, body, #player { width: 100%; height: 100%; margin: 0; border: 0; background: #000; overflow: hidden; }</style></head>
        <body><div id="player"></div>
        <script nonce="{nonce}">
        'use strict';
        let player, wanted, loaded;
        const tell = (value) => parent.postMessage(value, '*');
        // Birkaç saniyelik fark duyulmaz; her haberde sarmak sesi keserdi.
        function follow() {
          if (!player || !wanted) return;
          const at = wanted.at + (wanted.paused ? 0 : (Date.now() - wanted.since) / 1000);
          if (loaded !== wanted.video) {
            loaded = wanted.video;
            const video = { videoId: loaded, startSeconds: at };
            if (wanted.paused) player.cueVideoById(video); else player.loadVideoById(video);
            return;
          }
          if (wanted.paused) return player.pauseVideo();
          if (player.getPlayerState() === 0 && at >= player.getDuration()) return;
          if (!player.getVideoData()?.isLive && Math.abs(player.getCurrentTime() - at) > 4) player.seekTo(at, true);
          player.playVideo();
        }
        addEventListener('message', (e) => {
          if (e.source !== parent || typeof e.data?.video !== 'string') return;
          wanted = { ...e.data, since: Date.now() };
          follow();
        });
        function onYouTubeIframeAPIReady() {
          new YT.Player('player', {
            host: 'https://www.youtube-nocookie.com', playerVars: { playsinline: 1, rel: 0, mute: location.hash === '#sessiz' ? 1 : 0, origin: location.origin },
            events: {
              onReady: (e) => { player = e.target; tell({ ready: true }); follow(); },
              onStateChange: (e) => tell({ state: e.data, title: player?.getVideoData()?.title ?? '' }),
              onError: (e) => tell({ error: e.data }),
            },
          });
        }
        </script>
        <script nonce="{nonce}" src="https://www.youtube.com/iframe_api"></script></body></html>
        """;
}
