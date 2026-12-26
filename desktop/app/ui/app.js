'use strict';

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const call = (command, args = {}) => invoke('call', { command, args });

const state = {
  me: null, conversations: [], friends: [], requests: [],
  open: null, messages: [], editing: null, blocked: new Set(), trust: null, tab: 'room', calls: new Map(),
};

const time = (ms) => new Date(ms).toLocaleTimeString('tr-TR', { hour: '2-digit', minute: '2-digit' });
const day = (ms) => {
  const date = new Date(ms), today = new Date();
  const days = Math.round((new Date(today).setHours(0, 0, 0, 0) - new Date(date).setHours(0, 0, 0, 0)) / 864e5);
  if (days === 0) return 'Bugün';
  if (days === 1) return 'Dün';
  return date.toLocaleDateString('tr-TR', { day: 'numeric', month: 'long', year: date.getFullYear() === today.getFullYear() ? undefined : 'numeric' });
};

function show(view) {
  // Güncelleme ekranının üstüne başka ekran açılmaz.
  if (state.outdated) view = 'update';
  for (const id of ['problem', 'update', 'login', 'app']) $(id).hidden = id !== view;
}

const host = {
  call,
  get me() { return state.me; },
  title: (id) => state.conversations.find((c) => c.id === id)?.title ?? '',
  sheet: (title, ...children) => sheet(title, ...children),
  closeSheet: () => $('sheet').close(),
};
const voice = new VoiceCall(host, invoke, () => renderCall());
$('in-call').append(voice.card);
$('sharing').replaceWith(Object.assign(voice.sharing, { id: 'sharing', hidden: true }));
$('call-stage').replaceWith(voice.stage);
document.body.append(voice.said);
const room = new PomodoroRoom($('room'), host, voice);

// ───── Zorunlu güncelleme ─────

async function checkVersion() {
  const version = await call('version').catch(() => null);
  if (version?.required) outdated(version);
}

function outdated(version) {
  state.outdated = true;
  $('update-text').textContent = version
    ? `Bu bilgisayardaki sürüm ${version.current} artık çalışmıyor. ${version.latest} sürümünü kur; mesajların ve oturumun yerinde kalır.`
    : 'Bu bilgisayardaki sürüm artık çalışmıyor. Yenisini kur; mesajların ve oturumun yerinde kalır.';
  if ($('sheet').open) $('sheet').close();
  show('update');
}

$('update-go').addEventListener('click', () => invoke('download').catch(() => {}));

// ───── Giriş ─────

async function boot() {
  try {
    state.me = await call('me');
  } catch (e) {
    $('problem-text').textContent = message(e);
    $('problem-reset').hidden = e?.code !== 'startup';
    return show('problem');
  }
  if (state.me) return enter();
  const account = await call('account');
  if (account) {
    $('login-user').value = account.username;
    $('login-note').textContent = 'Oturumun kapanmış. Mesajların bu bilgisayarda duruyor, devam etmek için yeniden gir.';
  }
  show('login');
  registering(false);
  $(account ? 'login-pass' : 'login-user').focus();
}

$('login-form').addEventListener('submit', async (event) => {
  event.preventDefault();
  $('login-go').disabled = true;
  $('login-error').textContent = '';
  try {
    state.me = await call('login', { username: $('login-user').value, password: $('login-pass').value });
    await enter();
  } catch (e) {
    $('login-error').textContent = message(e);
  } finally {
    $('login-pass').value = '';
    $('login-go').disabled = false;
  }
});

function registering(on) {
  $('login-form').hidden = on;
  $('register-form').hidden = !on;
  $(on ? 'register-invite' : 'login-user').focus();
}
$('to-register').addEventListener('click', () => registering(true));
$('to-login').addEventListener('click', () => registering(false));

$('register-form').addEventListener('submit', async (event) => {
  event.preventDefault();
  const error = $('register-error');
  error.textContent = '';
  if ($('register-pass').value !== $('register-again').value) { error.textContent = 'Parolalar aynı değil.'; return; }
  $('register-go').disabled = true;
  try {
    const username = $('register-user').value.trim();
    const email = $('register-email').value.trim();
    await call('register', { invite: $('register-invite').value, email, username, password: $('register-pass').value });
    event.target.reset();
    registering(false);
    $('login-user').value = username;
    $('login-note').textContent = `Kayıt alındı. ${email} adresine gelen bağlantıya 30 dakika içinde tıkla. Yönetici onaylayınca buradan girebilirsin.`;
  } catch (e) {
    error.textContent = message(e);
  } finally {
    $('register-go').disabled = false;
  }
});

$('problem-reset').addEventListener('click', () => {
  confirmSheet('Verileri sil', 'Bu bilgisayardaki mesajlar kalıcı olarak silinir ve bilgisayar hesabına yeni cihaz olarak eklenir. Telefonundakiler etkilenmez.', 'Sil', () => invoke('reset'));
});

async function enter() {
  show('app');
  state.conversations = await call('conversations');
  await voice.resume();
  renderList();
  loadPeople();
}

// ───── Sol liste ─────

async function loadPeople() {
  try {
    [state.friends, state.requests] = await Promise.all([call('friends'), call('friendRequests')]);
    renderList();
    if (state.open) renderMessages();
  } catch { /* Bağlantı yokken sohbetler yine açılır; kişiler sonraki bağlantıda gelir. */ }
}

function renderList() {
  const query = $('search').value.trim().toLocaleLowerCase('tr');
  const matches = (name) => name.toLocaleLowerCase('tr').includes(query);
  const list = $('list');
  const scroll = list.scrollTop;
  const incoming = state.requests.filter((r) => r.direction.toLowerCase() === 'incoming');
  const talking = new Set(state.conversations.map((c) => c.peer).filter(Boolean));
  const chats = state.conversations.filter((c) => matches(c.title));
  const people = state.friends.filter((f) => !talking.has(f.userId) && matches(f.username));

  list.replaceChildren(
    ...(incoming.length ? [el('h3', { textContent: 'Gelen istekler' }), ...incoming.map(requestRow)] : []),
    ...chats.map(chatRow),
    ...(people.length ? [el('h3', { textContent: 'Kişiler' }), ...people.map(friendRow)] : []),
  );
  if (!list.childElementCount) {
    list.append(el('p', { className: 'quiet', textContent: query ? 'Eşleşen yok.' : 'Henüz kimse yok. Aşağıdan kişi ekle.' }));
  }
  list.scrollTop = scroll;
}

/** Satırdaki resim; adı yanında yazdığı için ekran okuyucuya söylenmez. */
function face(name, room) {
  const node = room ? el('span', { className: 'avatar' }, icon('kuyu')) : avatar(name);
  node.ariaHidden = 'true';
  return node;
}

function chatRow(c) {
  const row = el('button', { className: 'row', on: { click: () => openChat(c.id) } },
    face(c.title, c.pomodoro),
    el('strong', { textContent: c.title }),
    el('time', { textContent: c.lastAtMs ? (day(c.lastAtMs) === 'Bugün' ? time(c.lastAtMs) : day(c.lastAtMs)) : '' }),
    el('span', { className: 'last', }, ...(state.calls.get(c.id)?.length
      ? [micMark(false), `${state.calls.get(c.id).length} kişi aramada`] : [c.lastText ?? 'Henüz mesaj yok'])),
    c.unread ? el('span', { className: 'count', textContent: c.unread, ariaLabel: `${c.unread} okunmamış` }) : null);
  row.setAttribute('aria-current', String(c.id === state.open?.id));
  return row;
}

function friendRow(f) {
  return el('button', { className: f.isOnline ? 'row friend online' : 'row friend', on: { click: () => startWith(f) } },
    face(f.username),
    el('strong', { textContent: f.username }),
    el('time', { textContent: f.isOnline ? 'çevrimiçi' : '' }));
}

function requestRow(r) {
  const answer = (command) => async () => {
    try { await call(command, { id: r.id }); } catch (e) { return notice('İstek yanıtlanamadı', message(e)); }
    loadPeople();
  };
  return el('div', { className: 'request' }, el('strong', { textContent: r.otherUsername }),
    el('div', {}, el('button', { textContent: 'Kabul et', on: { click: answer('acceptFriend') } }),
      el('button', { textContent: 'Reddet', on: { click: answer('rejectFriend') } })));
}

async function startWith(friend) {
  try {
    const id = await call('openDirect', { userId: friend.userId });
    state.conversations = await call('conversations');
    await openChat(id);
  } catch (e) { notice('Sohbet açılamadı', message(e)); }
}

$('search').addEventListener('input', renderList);

// ───── Sohbet ─────

async function openChat(id) {
  const chat = state.conversations.find((c) => c.id === id);
  if (!chat) return;
  if (state.open?.id !== id) { $('draft').value = ''; stopEditing(); }
  state.open = chat;
  state.trust = null;
  $('empty').hidden = true;
  $('open-chat').hidden = false;
  $('chat-title').textContent = chat.title;
  $('chat-error').textContent = '';
  await loadMessages(true);
  renderList();
  renderTrust();
  if (chat.direct && chat.peer) checkTrust(chat);
  selectTab(chat.pomodoro ? state.tab : 'chat');
  if (!chat.direct) {
    const reply = await call('groupCall', { conversationId: id }).catch(() => null);
    if (reply) { state.calls.set(id, reply.participants); renderCall(); renderList(); }
  }
}

function selectTab(tab) {
  const { id, title, pomodoro } = state.open;
  if (pomodoro) state.tab = tab;
  $('tabs').hidden = !pomodoro;
  $('tab-room').setAttribute('aria-current', String(tab === 'room'));
  $('tab-chat').setAttribute('aria-current', String(tab === 'chat'));
  $('room').hidden = tab !== 'room';
  $('talk').hidden = tab === 'room';
  if (tab === 'room') room.open(id, title);
  else { room.close(); $('messages').scrollTop = $('messages').scrollHeight; $('draft').focus(); }
  renderCall();
}
$('tab-room').addEventListener('click', () => selectTab('room'));
$('tab-chat').addEventListener('click', () => selectTab('chat'));

function renderCall() {
  const chat = state.open;
  const inRoom = !$('room').hidden;
  if (inRoom) room.renderCall();
  $('call-slot').hidden = !chat || chat.direct || inRoom;
  if (!$('call-slot').hidden) mount($('call-slot'), callBar(voice, state.calls.get(chat.id) ?? [], chat.id, chat.title));
  voice.render(chat?.id === voice.active?.conversationId);
  // Başka sohbete geçince de arama elinin altında kalsın.
  $('in-call').hidden = !voice.active && !voice.cardNote.textContent;
}

async function loadMessages(toEnd = false) {
  const id = state.open?.id;
  if (!id) return;
  const rows = await call('messages', { conversationId: id, before: null });
  if (state.open?.id !== id) return;
  const box = $('messages');
  const atEnd = toEnd || box.scrollHeight - box.scrollTop - box.clientHeight < 80;
  // Kaydırıp yüklenmiş eski sayfalar yenilemede kaybolmasın.
  const oldest = rows[0]?.createdAtMs ?? Infinity;
  const kept = toEnd ? [] : state.messages.filter((m) => m.createdAtMs < oldest);
  state.messages = [...kept, ...rows];
  renderMessages();
  if (atEnd) box.scrollTop = box.scrollHeight;
  if (document.hasFocus() && !$('talk').hidden) markRead(id);
}

async function markRead(id) {
  try { await call('markRead', { conversationId: id }); } catch { /* Sonraki okumada yeniden denenir. */ }
  state.conversations = await call('conversations');
  renderList();
}

let loadingOlder = false;
$('messages').addEventListener('scroll', async () => {
  const box = $('messages');
  if (loadingOlder || box.scrollTop > 60 || !state.messages.length) return;
  loadingOlder = true;
  try {
    const id = state.open.id;
    const older = await call('messages', { conversationId: id, before: state.messages[0].createdAtMs });
    if (older.length && state.open?.id === id) {
      const height = box.scrollHeight;
      state.messages = [...older, ...state.messages];
      renderMessages();
      box.scrollTop += box.scrollHeight - height;
    }
  } finally { loadingOlder = false; }
});

function renderMessages() {
  const nodes = [];
  let lastDay = null, lastSender = null;
  for (const m of state.messages) {
    if (day(m.createdAtMs) !== lastDay) {
      lastDay = day(m.createdAtMs);
      lastSender = null;
      nodes.push(el('div', { className: 'day', textContent: lastDay }));
    }
    nodes.push(bubble(m, !state.open.direct && !m.mine && m.sender !== lastSender, m.sender !== lastSender));
    lastSender = m.sender;
  }
  $('messages').replaceChildren(...nodes);
}

function bubble(m, named, first) {
  const name = state.friends.find((f) => f.userId === m.sender)?.username ?? 'Grup üyesi';
  const status = m.status === 'sending' ? 'gönderiliyor' : m.status === 'failed' ? 'gönderilemedi' : time(m.createdAtMs);
  const act = (label, run) => el('button', { className: 'link', textContent: label, on: { click: run } });
  const acts = !m.mine ? [] : m.status === 'failed'
    ? [act('Tekrar dene', () => attempt(() => call('retry', { id: m.id })))]
    : m.status === 'sent' ? [act('Düzenle', () => startEditing(m)), act('Sil', () => removeMessage(m))] : [];
  const actions = el('span', { className: 'acts' }, ...acts);
  if (m.status === 'failed') actions.style.opacity = 1;
  return el('div', { className: `msg${m.mine ? ' mine' : ''}${first ? ' first' : ''}` },
    named ? el('div', { className: 'who', textContent: name }) : null,
    el('div', { className: 'body', textContent: m.status === 'unreadable' ? 'Bu mesaj bu cihazda açılamıyor.' : m.body }),
    el('div', { className: 'meta' }, actions, el('span', { textContent: status + (m.edited ? ' · düzenlendi' : '') })));
}

async function attempt(work) {
  $('chat-error').textContent = '';
  try {
    await work();
    return true;
  } catch (e) {
    $('chat-error').textContent = message(e);
    if (e?.code === 'needsApproval') checkTrust(state.open);
    return false;
  } finally {
    await loadMessages();
    state.conversations = await call('conversations');
    renderList();
  }
}

$('composer').addEventListener('submit', async (event) => {
  event.preventDefault();
  const text = $('draft').value.trim();
  if (!text || !state.open) return;
  const editing = state.editing;
  const id = state.open.id;
  $('draft').value = '';
  grow();
  if (editing) {
    stopEditing();
    if (!(await attempt(() => call('edit', { id: editing, text })))) $('draft').value = text;
    return;
  }
  const sending = attempt(() => call('send', { conversationId: id, text }));
  setTimeout(() => loadMessages(true), 30);
  await sending;
  $('messages').scrollTop = $('messages').scrollHeight;
});

function grow() {
  const draft = $('draft');
  draft.style.height = 'auto';
  draft.style.height = `${Math.min(draft.scrollHeight + 2, 160)}px`;
}
$('draft').addEventListener('input', grow);
$('draft').addEventListener('keydown', (event) => {
  if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
    event.preventDefault();
    $('composer').requestSubmit();
  } else if (event.key === 'Escape' && state.editing) stopEditing();
});

function startEditing(m) {
  state.editing = m.id;
  $('editing').hidden = false;
  $('draft').value = m.body;
  grow();
  $('draft').focus();
}
function stopEditing() {
  if (state.editing) $('draft').value = '';
  state.editing = null;
  $('editing').hidden = true;
  grow();
}
$('edit-cancel').addEventListener('click', stopEditing);

function removeMessage(m) {
  confirmSheet('Mesajı sil', 'Mesaj senden ve karşı taraftan silinir. Geri alınamaz.', 'Sil', () => attempt(() => call('delete', { id: m.id })));
}

// ───── Güvenlik ─────

async function checkTrust(chat) {
  try {
    const view = await call('security', { userId: chat.peer });
    if (state.open?.id !== chat.id) return;
    state.trust = view.trust;
    renderTrust();
  } catch { /* Ağ yokken son durum bilinmiyor; kilit yazısı bunu söyler. */ }
}

function renderTrust() {
  const chat = state.open;
  const lock = $('chat-lock');
  const text = !chat.direct ? 'Grup: uçtan uca şifreli değil' : {
    trusted: 'Uçtan uca şifreli', none: 'Şifreli cihazı yok',
    newDevice: 'Yeni cihaz var', changed: 'Cihazı değişti',
  }[state.trust] ?? 'Uçtan uca şifreli';
  lock.textContent = text;
  lock.disabled = !chat.direct;
  lock.className = `lock ${!chat.direct || state.trust === 'changed' || state.trust === 'none' ? 'warn' : 'ok'}`;
  const waiting = chat.direct && (state.trust === 'changed' || state.trust === 'newDevice' || state.blocked.has(chat.peer));
  $('banner').hidden = !waiting;
  $('banner-text').textContent = state.trust === 'changed'
    ? `${chat.title} başka bir cihaza geçmiş. Güvenlik kodunu karşılaştırıp onaylamadan mesaj gönderilmez.`
    : `${chat.title} onaylamadığın bir cihaz kullanıyor. O cihazdan gelenler onayını bekliyor.`;
}

$('chat-lock').addEventListener('click', () => securitySheet());
$('banner-go').addEventListener('click', () => securitySheet());

async function securitySheet() {
  const chat = state.open;
  let view;
  try { view = await call('security', { userId: chat.peer }); } catch (e) { return notice('Güvenlik bilgisi alınamadı', message(e)); }
  const pending = view.devices.filter((d) => !d.trusted).map((d) => d.curve25519);
  sheet(`${chat.title} ile güvenlik`,
    view.safetyNumber ? el('p', { textContent: 'Bu kodu yüz yüze ya da telefonda karşılaştırın. İki tarafta aynıysa araya kimse girmemiştir.' }) : null,
    view.safetyNumber ? el('div', { className: 'code', textContent: view.safetyNumber }) : el('p', { textContent: 'Karşı tarafın şifreli mesaj alabilen bir cihazı yok.' }),
    ...view.devices.map((d) => device(d, d.trusted ? 'Güveniliyor' : 'Onay bekliyor')),
    actions(pending.length ? el('button', {
      className: 'primary', textContent: pending.length > 1 ? 'Kod aynı, cihazlara güven' : 'Kod aynı, cihaza güven',
      on: {
        click: async () => {
          try { await call('trustDevices', { userId: chat.peer, curves: pending }); } catch (e) { return notice('Onaylanamadı', message(e)); }
          state.blocked.delete(chat.peer);
          $('sheet').close();
          await call('sync').catch(() => {});
          await loadMessages();
          checkTrust(chat);
        },
      },
    }) : null));
}

const device = (d, note, ...buttons) => el('div', { className: 'device' },
  el('div', { textContent: d.label }, el('small', { textContent: note })), ...buttons);

// ───── Hesap ─────

$('open-account').addEventListener('click', async () => {
  const me = state.me;
  let own = null;
  try { own = await call('security', { userId: me.id }); } catch { /* Cihaz listesi yalnızca bağlantı varken görünür. */ }
  const again = (command, args) => async () => {
    try { await call(command, args); } catch (e) { return notice('İşlem yapılamadı', message(e)); }
    $('open-account').click();
  };
  sheet(me.username,
    me.friendKey ? el('p', { textContent: 'Arkadaşlık anahtarın. Seni eklemek isteyene bunu ver:' }) : null,
    me.friendKey ? el('div', { className: 'code', textContent: me.friendKey }) : null,
    el('h3', { textContent: 'Cihazların' }),
    own ? null : el('p', { className: 'quiet', textContent: 'Bağlantı yok, cihazlar gösterilemiyor.' }),
    ...(own?.devices ?? []).map((d) => device(d,
      d.thisDevice ? 'Bu bilgisayar' : d.trusted ? 'Onaylı' : 'Tanımıyorsan kaldır, seninse onayla',
      d.trusted ? null : el('button', { textContent: 'Onayla', on: { click: again('approveOwnDevice', { deviceId: d.deviceId, curve25519: d.curve25519 }) } }),
      d.thisDevice ? null : el('button', { className: 'danger', textContent: 'Kaldır', on: { click: again('removeOwnDevice', { deviceId: d.deviceId }) } }))),
    actions(me.isAdmin ? el('button', { textContent: 'Yönetim', on: { click: () => adminSheet() } }) : null, el('button', {
      className: 'danger', textContent: 'Çıkış yap',
      on: {
        click: () => confirmSheet('Çıkış yap', 'Bu bilgisayardaki mesajlar kalıcı olarak silinir. Telefonundakiler durur.', 'Çık ve sil', async () => {
          await voice.leave();
          await call('logout');
          location.reload();
        }),
      },
    })));
});

// ───── Yönetim ─────

const until = (ms) => new Date(ms).toLocaleDateString('tr-TR', { day: 'numeric', month: 'long' });

async function adminSheet(created) {
  let pending, invitations;
  try {
    [pending, invitations] = await Promise.all([call('pendingUsers'), call('invitations')]);
  } catch (e) { return notice('Yönetim bilgisi alınamadı', message(e)); }
  const again = (command, args) => async () => {
    try { await call(command, args); } catch (e) { return notice('İşlem yapılamadı', message(e)); }
    adminSheet();
  };
  const row = (title, note, ...buttons) => el('div', { className: 'device' },
    el('div', { textContent: title }, el('small', { textContent: note })), ...buttons);
  const status = (i) => ({
    Active: `${until(i.expiresAtMs)} tarihine kadar geçerli`, Used: `${i.redeemedBy ?? 'Biri'} kullandı`, Expired: 'Geçersiz',
  })[i.status] ?? i.status;

  const note = el('input', { placeholder: 'Kimin için? (isteğe bağlı)', ariaLabel: 'Davet notu', maxLength: 255 });
  const days = el('input', { type: 'number', min: 1, max: 30, value: 7, required: true });
  const error = el('p', { className: 'error' });
  const form = el('form', {
    className: 'invite', on: {
      submit: async (event) => {
        event.preventDefault();
        try { adminSheet(await call('createInvitation', { note: note.value, days: Number(days.value) })); } catch (e) { error.textContent = message(e); }
      },
    },
  }, note, el('label', { textContent: 'Kaç gün geçerli ' }, days), error, el('button', { className: 'primary', textContent: 'Davet oluştur' }));

  sheet('Yönetim',
    created ? el('p', { textContent: `Davet kodu yalnızca şimdi görünür. ${until(created.expiresAtMs)} tarihine kadar geçerli:` }) : null,
    created ? el('div', { className: 'code token', textContent: created.token }) : null,
    el('h3', { textContent: `Onay bekleyenler (${pending.length})` }),
    pending.length ? null : el('p', { className: 'quiet', textContent: 'Bekleyen kullanıcı yok.' }),
    ...pending.map((u) => row(u.username, u.email,
      el('button', { textContent: 'Onayla', on: { click: again('decideUser', { userId: u.id, approve: true }) } }),
      el('button', {
        className: 'danger', textContent: 'Reddet',
        on: { click: () => confirmSheet('Başvuruyu reddet', `${u.username} hesabını kullanamaz.`, 'Reddet', again('decideUser', { userId: u.id, approve: false })) },
      }))),
    el('h3', { textContent: 'Yeni davet' }), form,
    invitations.length ? el('h3', { textContent: 'Davetler' }) : null,
    ...invitations.map((i) => row(i.note || 'Notsuz davet', status(i),
      i.status === 'Active' ? el('button', { className: 'danger', textContent: 'İptal et', on: { click: again('revokeInvitation', { id: i.id }) } }) : null)),
    actions());
}

$('add-friend').addEventListener('click', () => {
  const input = el('input', { placeholder: 'Anahtar ya da davet bağlantısı', ariaLabel: 'Anahtar ya da davet bağlantısı' });
  const error = el('p', { className: 'error' });
  const form = el('form', {
    id: 'add-form', on: {
      submit: async (event) => {
        event.preventDefault();
        try { await call('addFriend', { input: input.value }); } catch (e) { error.textContent = message(e); return; }
        $('sheet').close();
        loadPeople();
      },
    },
  }, input, error);
  const go = el('button', { className: 'primary', textContent: 'Ekle' });
  go.setAttribute('form', 'add-form');
  sheet('Kişi ekle', el('p', { textContent: 'Karşı tarafın verdiği anahtarı ya da davet bağlantısını yapıştır.' }), form, actions(go));
  input.focus();
});

$('add-group').addEventListener('click', () => {
  if (!state.friends.length) return notice('Yeni grup', 'Önce kişi eklemelisin.');
  const name = el('input', { placeholder: 'Grubun adı', ariaLabel: 'Grubun adı', maxLength: 100, required: true });
  const pomodoro = el('input', { type: 'checkbox' });
  const people = state.friends.map((f) => ({ id: f.userId, box: el('input', { type: 'checkbox' }), name: f.username }));
  const error = el('p', { className: 'error' });
  const form = el('form', {
    id: 'group-form', className: 'invite', on: {
      submit: async (event) => {
        event.preventDefault();
        const members = people.filter((p) => p.box.checked).map((p) => p.id);
        if (!members.length) { error.textContent = 'En az bir kişi seç.'; return; }
        try {
          const id = await call('createGroup', { name: name.value.trim(), members, pomodoro: pomodoro.checked });
          state.conversations = await call('conversations');
          $('sheet').close();
          await openChat(id);
        } catch (e) { error.textContent = message(e); }
      },
    },
  }, name, el('label', { className: 'pick' }, pomodoro, el('span', {}, icon('kuyu'), 'Pomodoro grubu',
    el('small', { textContent: 'Ortak sayaç, hep açık çalışma odası ve haftalık yarış' }))),
  el('div', { className: 'picks' }, ...people.map((p) => el('label', { className: 'pick' }, p.box, p.name))), error);
  const go = el('button', { className: 'primary', textContent: 'Kur' });
  go.setAttribute('form', 'group-form');
  sheet('Yeni grup', form, actions(go));
  name.focus();
});

// ───── Pencereler ─────

const actions = (...buttons) => el('div', { className: 'actions' },
  el('button', { textContent: 'Kapat', on: { click: () => $('sheet').close() } }), ...buttons.filter(Boolean));

function sheet(title, ...children) {
  $('sheet-body').replaceChildren(el('h2', { textContent: title }), ...children.filter(Boolean));
  if (!$('sheet').open) $('sheet').showModal();
}
const notice = (title, text) => sheet(title, el('p', { textContent: text }), actions());
function confirmSheet(title, text, label, run) {
  sheet(title, el('p', { textContent: text }), actions(el('button', {
    className: 'danger', textContent: label,
    on: { click: async () => { $('sheet').close(); try { await run(); } catch (e) { notice(title, message(e)); } } },
  })));
}

// ───── Arka plandan gelen haberler ─────

listen('update', async ({ payload }) => {
  if (payload.type === 'upgradeRequired') { outdated(); return checkVersion(); }
  if (payload.type === 'online' && state.outdated) return location.reload();
  if (!state.me) return;
  voice.update(payload);
  room.update(payload);
  switch (payload.type) {
    case 'online': $('net').textContent = ''; loadPeople(); break;
    case 'offline': $('net').textContent = 'Bağlanılıyor…'; $('net').title = payload.message; break;
    case 'signedOut': location.reload(); break;
    case 'friends': loadPeople(); break;
    case 'call':
      state.calls.set(payload.state.conversationId, payload.state.participants);
      renderCall();
      renderList();
      break;
    case 'changed':
      payload.blocked.forEach((user) => state.blocked.add(user));
      state.conversations = await call('conversations');
      renderList();
      if (state.open) { await loadMessages(); renderTrust(); }
      if (payload.received) loadPeople();
  }
});

window.addEventListener('focus', () => { if (state.open && !$('talk').hidden) markRead(state.open.id); });
window.addEventListener('keydown', (event) => {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k' && state.me) {
    event.preventDefault();
    $('search').select();
  }
});

// Büyük kuyu resmi yoksa ödüldeki küçük olanı yeter.
for (const well of document.querySelectorAll('.well')) {
  well.addEventListener('error', () => { well.src = 'odul/kuyu.webp'; }, { once: true });
  if (well.complete && !well.naturalWidth) well.src = 'odul/kuyu.webp';
}

boot();
checkVersion();
