'use strict';

/* Android ve iPhone, odayı ve grup aramasını bu sayfada gösterir; istekleri uygulamanın kendisi yapar. */
const Phone = (() => {
  const waiting = new Map();
  const state = { me: { id: '' }, open: null, participants: [] };
  let next = 0;

  const post = (value) => {
    const text = JSON.stringify(value);
    if (window.MimirNative) window.MimirNative.post(text);
    else window.webkit.messageHandlers.mimir.postMessage(text);
  };

  const host = {
    get me() { return state.me; },
    bell: (silent) => post({ command: 'bell', args: { silent } }),
    call: (command, args = {}) => new Promise((resolve, reject) => {
      const id = ++next;
      waiting.set(id, { resolve, reject });
      post({ id, command, args });
    }),
  };

  const $ = (id) => document.getElementById(id);
  let told = '';
  const voice = new GroupCall(host, () => {
    // Ses düzeyi sık değişir; uygulamaya yalnızca aramanın durumu değişince haber verilir.
    const { conversationId, title } = voice.active ?? {};
    const now = JSON.stringify({ active: !!voice.active, muted: voice.muted, conversationId, title });
    if (now !== told) { told = now; post({ command: 'voice', args: JSON.parse(now) }); }
    render();
  });
  const room = new PomodoroRoom($('room'), host, voice);
  const error = el('p', { className: 'error', role: 'alert' });

  function render() {
    if (!state.open) return;
    if (state.open.pomodoro) return room.renderCall();
    $('only-call').replaceChildren(
      el('p', { className: 'quiet', textContent: 'Gruptaki herkes istediği an girip çıkabilir. En fazla 8 kişi.' }),
      callBar(voice, state.participants, state.open.id, state.open.title, (text) => { error.textContent = text; }), error);
  }

  async function loadCall() {
    const id = state.open?.id;
    if (!id || state.open.pomodoro) return;
    try {
      const { participants } = await host.call('groupCall', { conversationId: id });
      if (state.open?.id !== id) return;
      state.participants = participants;
      error.textContent = '';
    } catch (e) { error.textContent = message(e); }
    render();
  }

  // Uygulamanın teması telefonunkinden farklı seçilebilir; sayfa uygulamaya uyar.
  function paint(dark) {
    document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
    for (const sheet of document.styleSheets)
      for (const rule of sheet.cssRules)
        if (rule instanceof CSSMediaRule && (rule.themed ??= rule.conditionText.includes('prefers-color-scheme'))) rule.media.mediaText = dark ? 'all' : 'not all';
  }

  return {
    open(chat) {
      if (chat.dark != null) paint(chat.dark);
      state.me = chat.me;
      state.open = chat;
      state.participants = [];
      error.textContent = '';
      $('room').hidden = !chat.pomodoro;
      $('only-call').hidden = chat.pomodoro;
      window.scrollTo(0, 0);
      if (chat.pomodoro) room.open(chat.id, chat.title);
      else { room.close(); render(); loadCall(); }
    },
    close() { state.open = null; room.close(); },
    leaveCall: () => voice.leave(),
    push(payload) {
      voice.update(payload);
      room.update(payload);
      if (payload.type === 'call' && payload.state.conversationId === state.open?.id) { state.participants = payload.state.participants; render(); }
      if (payload.type === 'online') loadCall();
    },
    reply(id, result) {
      const call = waiting.get(id);
      waiting.delete(id);
      if (result.error) call?.reject(result.error); else call?.resolve(result.ok);
    },
    ready() {
      post({ command: 'ready', args: {} });
      host.bell(PomodoroRoom.silent);
    },
  };
})();

Phone.ready();
