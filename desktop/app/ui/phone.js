'use strict';

/* Android ve iPhone pomodoro odasını bu sayfada gösterir; istekleri de aramayı da uygulamanın kendisi yapar. */

/** Odadaki arama satırı: aramada kimlerin olduğu ve uygulamanın arama ekranına geçiş. */
function callBar(call, participants, conversationId, title) {
  const here = call.conversationId === conversationId;
  const people = participants.map((p) => {
    const speaking = !p.muted && call.speaking(p.userId);
    return el('span', { className: `voice${speaking ? ' speaking' : p.muted ? ' muted' : ''}`, title: p.muted ? 'sessizde' : speaking ? 'konuşuyor' : '' },
      micMark(p.muted), p.username, p.screen ? ' (ekranını paylaşıyor)' : p.camera ? ' (kamerası açık)' : null);
  });
  return el('div', { className: 'callbar' },
    el('div', { className: 'voices' }, ...(people.length ? people : [el('span', { className: 'quiet', textContent: 'Aramada kimse yok' })])),
    el('div', { className: 'callbuttons' }, el('button', {
      className: here ? '' : 'primary',
      textContent: here ? 'Arama ekranını aç' : participants.length ? 'Aramaya katıl' : 'Arama aç',
      on: { click: () => call.open(conversationId, title) },
    })));
}

const Phone = (() => {
  const waiting = new Map();
  const state = { me: { id: '' }, open: null };
  let next = 0;

  const post = (value) => {
    const text = JSON.stringify(value);
    if (window.MimirNative) window.MimirNative.post(text);
    else window.webkit.messageHandlers.mimir.postMessage(text);
  };

  const host = {
    get me() { return state.me; },
    tab: (tab) => select(tab),
    due: (count) => dueBadge($('tab-plan'), count),
    bell: (silent) => post({ command: 'bell', args: { silent } }),
    call: (command, args = {}) => new Promise((resolve, reject) => {
      const id = ++next;
      waiting.set(id, { resolve, reject });
      post({ id, command, args });
    }),
  };

  const $ = (id) => document.getElementById(id);
  const voice = {
    conversationId: null,
    talking: new Set(),
    speaking: (userId) => voice.talking.has(userId),
    open: (conversationId, title) => post({ command: 'openCall', args: { conversationId, title } }),
  };
  const room = new PomodoroRoom($('room'), host, voice);

  let entry = 'room', view = 'room';
  function select(tab) {
    view = tab;
    for (const name of ['room', 'plan']) $(`tab-${name}`).setAttribute('aria-current', String(tab === name));
    document.body.classList.toggle('planning', tab === 'plan');
    room.show(tab);
    window.scrollTo(0, 0);
  }
  $('tab-room').addEventListener('click', () => select('room'));
  $('tab-plan').addEventListener('click', () => select('plan'));
  // Yazışma uygulamanın kendi ekranındadır.
  $('tab-chat').addEventListener('click', () => post({ command: 'openChat', args: {} }));

  // Profil'den odasız açılan hikâye; odanınkinden ayrıdır ki kapanınca oda canlanmasın.
  let telling = false, level;
  const story = new StoryPlayer(() => ({ id: state.me.id, level }));
  story.onleave = () => {
    if (telling) post({ command: 'closeStory', args: {} });
    telling = false;
  };

  // Seviye odaların hepsinde aynıdır; okunamazsa cihazdaki son seviye geçerli kalır.
  async function readLevel() {
    const group = (await host.call('conversations')).find((c) => c.pomodoro);
    if (!group) return;
    const { levels } = await host.call('room', { conversationId: group.id, action: 'state' });
    level = levels.mine.level;
    story.refresh();
  }

  // Fotoğraflar gelmeden de oda açılır; baş harfler onların yerini tutar.
  const loadPhotos = () => host.call('avatars', { refresh: true }).then((all) => { showPhotos(all); room.renderCall(); }).catch(() => {});

  // Uygulamanın teması telefonunkinden farklı seçilebilir; sayfa uygulamaya uyar.
  function paint(dark) {
    document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
    for (const sheet of document.styleSheets)
      for (const rule of sheet.cssRules)
        if (rule instanceof CSSMediaRule && (rule.themed ??= rule.conditionText.includes('prefers-color-scheme'))) rule.media.mediaText = dark ? 'all' : 'not all';
  }

  return {
    open(chat) {
      telling = false;
      story.close();
      if (chat.dark != null) paint(chat.dark);
      state.me = chat.me;
      state.open = chat;
      $('room').hidden = $('tabs').hidden = false;
      room.open(chat.id, chat.title);
      select(entry = chat.view === 'plan' ? 'plan' : 'room');
      loadPhotos();
    },
    close() {
      telling = false;
      story.close();
      state.open = null;
      room.close();
    },
    story(me) {
      if (state.open) this.close();
      state.me = me;
      level = undefined;
      $('room').hidden = $('tabs').hidden = true;
      document.body.classList.remove('planning');
      telling = true;
      story.open();
      readLevel().catch(() => {});
    },
    /** Geri tuşu: üstteki pencereyi kapatır, sonra girilen sekmeye döner; yapacak bir şey yoksa false döner ve odadan çıkılır. */
    dismiss() {
      if (StoryPlayer.open) return room.story.back(), true;
      const top = [...document.querySelectorAll('dialog[open]')].at(-1);
      if (top) return top.close(), true;
      if (view === entry) return false;
      select(entry);
      return true;
    },
    back() { if (StoryPlayer.open) story.back(); else post({ command: 'closeStory', args: {} }); },
    push(payload) {
      if (payload.type === 'voice') {
        voice.conversationId = payload.conversationId;
        voice.talking = new Set(payload.speaking);
        if (state.open) room.renderCall();
        return;
      }
      if (payload.type === 'online') loadPhotos();
      room.update(payload);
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
