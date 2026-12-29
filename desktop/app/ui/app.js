'use strict';

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const call = (command, args = {}) => invoke('call', { command, args });

const state = {
  me: null, conversations: [], friends: [], requests: [],
  open: null, members: new Map(), messages: [], editing: null, blocked: new Set(), trust: null, guard: null, tab: 'room', calls: new Map(),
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
  for (const id of ['problem', 'update', 'removed', 'login', 'app']) $(id).hidden = id !== view;
}

const host = {
  call,
  chime: (focus) => invoke('chime', { focus }),
  youtube: (video, seconds) => void invoke('youtube', { video, seconds }),
  get me() { return state.me; },
  title: (id) => state.conversations.find((c) => c.id === id)?.title ?? '',
  tab: (tab) => selectTab(tab),
  due: (count) => dueBadge($('tab-plan'), count),
  sheet: (title, ...children) => sheet(title, ...children),
  closeSheet: () => $('sheet').close(),
};
const voice = new VoiceCall(host, invoke, () => renderCall());
$('in-call').append(voice.card);
$('sharing').replaceWith(Object.assign(voice.sharing, { id: 'sharing', hidden: true }));
$('call-stage').replaceWith(voice.stage);
document.body.append(voice.said);
const ring = new CallRing(host, voice, (id) => openChat(id));
const room = new PomodoroRoom($('room'), host, voice);
const typing = new TypingState(call, () => renderState());
const chatPhotos = new ChatPhotos(host, {
  target: () => (state.me && state.open && !$('talk').hidden ? state.open : null),
  send: (chat, id) => {
    const sending = attempt(() => call('retry', { id }));
    if (state.open?.id === chat.id) loadMessages(true);
    return sending;
  },
});
$('draft').before(chatPhotos.button);

// ───── Zorunlu güncelleme ─────

async function checkVersion() {
  const version = await call('version').catch(() => null);
  if (version?.required) outdated(version);
}

function outdated(version) {
  state.outdated = true;
  $('update-text').textContent = version
    ? `Bu bilgisayardaki sürüm ${version.current} artık çalışmıyor. ${version.latest} sürümüne geç; mesajların ve oturumun yerinde kalır.`
    : 'Bu bilgisayardaki sürüm artık çalışmıyor. Yenisini kur; mesajların ve oturumun yerinde kalır.';
  if ($('sheet').open) $('sheet').close();
  show('update');
}

$('update-go').addEventListener('click', async () => {
  const go = $('update-go');
  go.disabled = true;
  go.textContent = 'Güncelleniyor…';
  $('update-error').textContent = '';
  $('update-other').hidden = true;
  try {
    await invoke('update');
  } catch (e) {
    $('update-error').textContent = message(e);
    // İmzası tutmayan pakette elle kurma yolu gösterilmez.
    $('update-other').hidden = e?.code === 'forged';
    go.disabled = false;
    go.textContent = 'Yeniden dene';
  }
});
$('update-other').addEventListener('click', () => invoke('download').catch(() => {}));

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
  if (await call('deviceRemoved')) return show('removed');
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
    if (e?.code === 'deviceRemoved') show('removed');
    $('login-error').textContent = message(e);
  } finally {
    $('login-pass').value = '';
    $('login-go').disabled = false;
  }
});

$('removed-wipe').addEventListener('click', () => confirmSheet('Mesajları sil', 'Bu bilgisayardaki mesajlar kalıcı olarak silinir. Öbür cihazlarındakiler durur.', 'Sil ve yeniden gir', async () => {
  await call('logout');
  location.reload();
}));

function registering(on) {
  $('login-form').hidden = on;
  $('register-form').hidden = !on;
  $('reset-form').hidden = true;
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

const RESET_NOTE = 'Hesabını yaz, e-postana 15 dakika geçerli bir kod gönderelim. Doğrulama e-postası ulaşmadıysa da bu yolu kullan.';

function resetStep(second) {
  $('reset-second').hidden = !second;
  $('reset-second').disabled = !second;
  $('reset-resend').hidden = !second;
  $('reset-user').readOnly = second;
  $('reset-go').textContent = second ? 'Parolayı yenile' : 'Kod gönder';
  $('reset-note').textContent = second
    ? 'Bu hesap varsa e-postasına 8 haneli bir kod gitti. Gelmediyse istenmeyen posta klasörüne de bak.' : RESET_NOTE;
  $('reset-error').textContent = '';
  $(second ? 'reset-code' : 'reset-user').focus();
}
$('to-reset').addEventListener('click', () => {
  $('login-form').hidden = true;
  $('reset-form').hidden = false;
  $('reset-form').reset();
  $('reset-user').value = $('login-user').value;
  resetStep(false);
});
$('reset-back').addEventListener('click', () => { $('reset-form').reset(); registering(false); });

/** İki düğme de aynı anda kilitlenir; kod istemek öncekini geçersiz kılar. */
async function resetting(work) {
  $('reset-go').disabled = $('reset-resend').disabled = true;
  $('reset-error').textContent = '';
  try {
    await work();
  } catch (e) {
    $('reset-error').textContent = message(e);
  } finally {
    $('reset-go').disabled = $('reset-resend').disabled = false;
  }
}
const requestCode = () => resetting(async () => {
  await call('forgotPassword', { account: $('reset-user').value });
  $('reset-code').value = '';
  resetStep(true);
});
$('reset-resend').addEventListener('click', requestCode);

$('reset-form').addEventListener('submit', (event) => {
  event.preventDefault();
  if ($('reset-second').hidden) return requestCode();
  if ($('reset-pass').value !== $('reset-again').value) { $('reset-error').textContent = 'Parolalar aynı değil.'; return; }
  return resetting(async () => {
    const account = $('reset-user').value.trim();
    const status = await call('resetPassword', { account, code: $('reset-code').value, password: $('reset-pass').value });
    $('reset-form').reset();
    registering(false);
    $('login-user').value = account;
    $('login-note').textContent = status === 'Active'
      ? 'Parolan yenilendi. Yeni parolanla gir.'
      : 'Parolan yenilendi, e-postan doğrulandı. Yönetici onaylayınca buradan girebilirsin.';
    $('login-pass').focus();
  });
});

$('problem-reset').addEventListener('click', () => {
  confirmSheet('Verileri sil', 'Bu bilgisayardaki mesajlar kalıcı olarak silinir ve bilgisayar hesabına yeni cihaz olarak eklenir. Telefonundakiler etkilenmez.', 'Sil', () => invoke('reset'));
});

async function enter() {
  show('app');
  state.conversations = await call('conversations');
  await voice.resume();
  renderList();
  checkOwnDevices();
  loadPeople();
  // Bağlantı hiç kurulmadıysa bunu bildiren bir olay da gelmez.
  setTimeout(async () => { if (!await call('online')) offline(); }, 6000);
  // Pencere açılmadan gelen arama haberi kaçmış olabilir.
  call('ringingCalls').then((calls) => ring.update({ type: 'ringing', calls })).catch(() => {});
  await loadPhotos(false);
  loadPhotos();
}

// ───── Sol liste ─────

function offline(why = '') {
  $('net').textContent = 'Bağlantı yok, yeniden deneniyor…';
  $('net').title = why;
}

async function loadPeople() {
  try {
    [state.friends, state.requests] = await Promise.all([call('friends'), call('friendRequests')]);
    renderList();
    renderCall();
    renderState();
    if (state.open) renderMessages();
  } catch { /* Bağlantı yokken sohbetler yine açılır; kişiler sonraki bağlantıda gelir. */ }
}

async function loadPhotos(refresh = true) {
  try {
    showPhotos(await call('avatars', { refresh }));
    renderList();
    room.renderCall();
  } catch { /* Fotoğrafsız da çalışır; sonraki bağlantıda yeniden denenir. */ }
}

/** Seçilen resmin ortasından küçük bir kare; özgün dosya bilgisayardan çıkmaz. */
async function smallPhoto(file) {
  const image = await createImageBitmap(file).catch(() => { throw 'Bu dosya bir resim olarak açılamadı.'; });
  const side = Math.min(image.width, image.height);
  const canvas = el('canvas', { width: 256, height: 256 });
  const paint = canvas.getContext('2d');
  paint.imageSmoothingQuality = 'high';
  // JPEG saydamlık taşımaz; zemin verilmezse saydam yerler siyah çıkar.
  paint.fillStyle = '#fff';
  paint.fillRect(0, 0, 256, 256);
  paint.drawImage(image, (image.width - side) / 2, (image.height - side) / 2, side, side, 0, 0, 256, 256);
  image.close();
  return canvas.toDataURL('image/jpeg', .85).split(',')[1];
}

/** Kendi adın ve fotoğrafın. */
function profile(name) {
  const error = el('p', { className: 'error' });
  const save = async (work) => {
    error.textContent = '';
    try { await work(); } catch (e) { error.textContent = message(e); return; }
    await loadPhotos();
    node.replaceWith(profile(name));
  };
  const file = el('input', { type: 'file', accept: 'image/*', hidden: true, on: {
    change: () => file.files[0] && save(async () => call('setAvatar', { jpeg: await smallPhoto(file.files[0]) })),
  } });
  const picture = avatar(name);
  picture.ariaHidden = 'true';
  const node = el('div', { className: 'profile' }, picture, el('div', {},
    el('strong', { textContent: name }), file,
    el('button', { textContent: photos.has(name) ? 'Fotoğrafı değiştir' : 'Fotoğraf seç', on: { click: () => file.click() } }),
    photos.has(name) ? el('button', { textContent: 'Kaldır', on: { click: () => save(() => call('removeAvatar')) } }) : null, error));
  return node;
}

function renderList() {
  const query = $('search').value.trim().toLocaleLowerCase('tr');
  const matches = (name) => name.toLocaleLowerCase('tr').includes(query);
  const list = $('list');
  const scroll = list.scrollTop;
  const incoming = state.requests.filter((r) => r.direction.toLowerCase() === 'incoming');
  const outgoing = state.requests.filter((r) => !incoming.includes(r) && matches(r.otherUsername));
  const talking = new Set(state.conversations.map((c) => c.peer).filter(Boolean));
  const chats = state.conversations.filter((c) => matches(c.title));
  const people = state.friends.filter((f) => !talking.has(f.userId) && matches(f.username));

  list.replaceChildren(
    ...(incoming.length ? [el('h3', { textContent: 'Gelen istekler' }), ...incoming.map(requestRow)] : []),
    ...chats.map(chatRow),
    ...(people.length ? [el('h3', { textContent: 'Kişiler' }), ...people.map(friendRow)] : []),
    ...(outgoing.length ? [el('h3', { textContent: 'Gönderdiğin istekler' }), ...outgoing.map(sentRow)] : []),
  );
  if (!list.childElementCount) {
    list.append(el('p', { className: 'quiet', textContent: query ? 'Eşleşen yok.' : 'Henüz kimse yok. Aşağıdan kişi ekle.' }));
  }
  list.scrollTop = scroll;
}

/** Satırdaki resim; adı yanında yazdığı için ekran okuyucuya söylenmez. */
function face(name, room, group) {
  // Birinin adını taşıyan grup onun fotoğrafıyla görünmez.
  const node = room ? el('span', { className: 'avatar' }, icon('kuyu')) : group ? avatar(name, null, null) : avatar(name);
  node.ariaHidden = 'true';
  return node;
}

function chatRow(c) {
  const row = el('button', { className: 'row', on: { click: () => openChat(c.id) } },
    face(c.title, c.pomodoro, !c.peer),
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

function sentRow(r) {
  return el('div', { className: 'request' }, el('strong', { textContent: r.otherUsername }),
    el('span', { className: 'quiet', textContent: 'Onayını bekliyor' }));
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
  if (state.open?.id !== id) { typing.stop(); host.due(0); $('draft').value = ''; stopEditing(); }
  state.open = chat;
  state.trust = null;
  state.guard = null;
  $('chat-info').hidden = chat.direct;
  $('empty').hidden = true;
  $('open-chat').hidden = false;
  $('chat-title').textContent = chat.title;
  $('chat-error').textContent = '';
  renderState();
  await loadMessages(true);
  renderList();
  renderTrust();
  if (chat.direct && chat.peer) checkTrust(chat);
  else checkGroup(chat);
  selectTab(chat.pomodoro ? state.tab : 'chat');
  const reply = await call('groupCall', { conversationId: id }).catch(() => null);
  if (reply) { state.calls.set(id, reply.participants); renderCall(); renderList(); }
  if (!chat.direct) void loadMembers(id);
}

/** Arkadaşın olmayan üyelerin adı yalnızca grubun ayrıntısında yazar. */
async function loadMembers(id) {
  const group = await call('group', { conversationId: id }).catch(() => null);
  if (!group) return;
  for (const m of group.members) state.members.set(m.userId, m.username);
  if (state.open?.id === id) renderMessages();
}

/** Başlığın altı: yazan varsa o, yoksa karşı tarafın son görülmesi. */
function renderState() {
  const chat = state.open;
  if (!chat) return;
  const writers = typing.in(chat.id).filter((id) => id !== state.me.id);
  const name = (id) => state.friends.find((f) => f.userId === id)?.username ?? state.members.get(id);
  $('chat-state').textContent = !writers.length ? (chat.direct ? presence(state.friends.find((f) => f.userId === chat.peer)) : '')
    : chat.direct ? 'yazıyor…' : writers.length === 1 && name(writers[0]) ? `${name(writers[0])} yazıyor…`
      : writers.length === 1 ? 'biri yazıyor…' : `${writers.length} kişi yazıyor…`;
}
// "5 dk önce" ekran açık dururken eskimesin.
setInterval(renderState, 60000);

/** Açık sohbet listeden düştüyse (silindi, çıkarıldın) kapanır; adı değiştiyse yenilenir. */
function followOpen() {
  const calling = voice.active?.conversationId;
  if (calling && !state.conversations.some((c) => c.id === calling)) voice.leave();
  if (!state.open) return;
  const chat = state.conversations.find((c) => c.id === state.open.id);
  if (chat) {
    if (chat.title !== state.open.title || chat.memberCount !== state.open.memberCount) {
      if (!chat.direct) loadMembers(chat.id);
    }
    const changed = chat.encrypted !== state.open.encrypted || chat.memberCount !== state.open.memberCount;
    state.open = chat;
    $('chat-title').textContent = chat.title;
    if (changed && !chat.direct) { renderTrust(); checkGroup(chat); }
    return;
  }
  stopEditing();
  room.close();
  room.music.watch(null);
  state.open = null;
  state.messages = [];
  $('open-chat').hidden = true;
  $('empty').hidden = false;
  renderCall();
}

function selectTab(tab) {
  const { id, title, pomodoro } = state.open;
  if (pomodoro) state.tab = tab;
  $('tabs').hidden = !pomodoro;
  $('open-chat').classList.toggle('planning', tab === 'plan');
  for (const name of ['room', 'chat', 'plan', 'calendar', 'race', 'level']) $(`tab-${name}`).setAttribute('aria-current', String(tab === name));
  $('room').hidden = tab === 'chat';
  $('talk').hidden = tab !== 'chat';
  room.music.watch(pomodoro ? id : null);
  if (tab !== 'chat') {
    if (room.id !== id) void room.open(id, title);
    room.show(tab);
  } else { room.close(); $('messages').scrollTop = $('messages').scrollHeight; $('draft').focus(); }
  renderCall();
}
for (const tab of $('tabs').children) tab.addEventListener('click', () => selectTab(tab.id.slice(4)));

function renderCall() {
  const chat = state.open;
  const inRoom = !$('room').hidden;
  if (inRoom) room.renderCall();
  // Birebir arama yalnızca arkadaşlar arasındadır; süren arama her durumda kapatılabilsin.
  const callable = chat && (!chat.direct || voice.active?.conversationId === chat.id || state.friends.some((f) => f.userId === chat.peer));
  $('call-slot').hidden = !callable || inRoom;
  if (!$('call-slot').hidden) mount($('call-slot'), callBar(voice, state.calls.get(chat.id) ?? [], chat.id, chat.title, chat.direct));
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
  // Kaydırıp yüklenmiş eski sayfalar kalsın. Dolmayan sayfa sohbetin tamamıdır; saati sunucuda değişen mesaj ikinci kez görünmesin.
  const oldest = rows[0]?.createdAtMs, ids = new Set(rows.map((m) => m.id));
  const kept = toEnd || rows.length < 60 ? [] : state.messages.filter((m) => m.createdAtMs < oldest && !ids.has(m.id));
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
    if (m.status === 'notice') {
      nodes.push(el('div', { className: 'note', textContent: m.body }));
      lastSender = null;
      continue;
    }
    nodes.push(bubble(m, !state.open.direct && !m.mine && m.sender !== lastSender, m.sender !== lastSender));
    lastSender = m.sender;
  }
  $('messages').replaceChildren(...nodes);
  chatPhotos.keep(state.messages);
}

function bubble(m, named, first) {
  const name = state.friends.find((f) => f.userId === m.sender)?.username ?? state.members.get(m.sender) ?? 'Grup üyesi';
  const status = m.status === 'sending' ? 'gönderiliyor' : m.status === 'failed' ? 'gönderilemedi' : time(m.createdAtMs);
  const act = (label, run) => el('button', { className: 'link', textContent: label, on: { click: run } });
  const acts = !m.mine ? [] : m.status === 'failed'
    ? [act('Tekrar dene', () => { attempt(() => call('retry', { id: m.id })); setTimeout(loadMessages, 30); }), act('Sil', () => removeMessage(m))]
    : m.status === 'sent' ? [m.photo ? null : act('Düzenle', () => startEditing(m)), act('Sil', () => removeMessage(m))] : [];
  const actions = el('span', { className: 'acts' }, ...acts.filter(Boolean));
  if (m.status === 'failed') actions.style.opacity = 1;
  return el('div', { className: `msg${m.mine ? ' mine' : ''}${first ? ' first' : ''}` },
    named ? el('div', { className: 'who', textContent: name }) : null,
    m.photo ? el('div', { className: 'body has-photo' }, chatPhotos.node(m, name))
      : el('div', { className: 'body', textContent: m.status === 'unreadable' ? 'Bu mesaj bu cihazda açılamıyor.' : m.body }),
    el('div', { className: 'meta' }, actions, el('span', { textContent: status + (m.edited ? ' · düzenlendi' : '') })));
}

async function attempt(work) {
  const chat = state.open;
  $('chat-error').textContent = '';
  try {
    await work();
    return true;
  } catch (e) {
    // Yükleme sürerken başka sohbete geçilmiş olabilir; hata yalnızca kendi sohbetinde yazar.
    if (state.open?.id !== chat?.id) return false;
    $('chat-error').textContent = state.open?.direct ? message(e) : groupMessage(e);
    if (e?.code === 'needsApproval' && state.open?.direct) checkTrust(state.open);
    else if (!state.open?.direct) checkGroup();
    return false;
  } finally {
    await loadMessages();
    state.conversations = await call('conversations');
    followOpen();
    renderList();
  }
}

$('composer').addEventListener('submit', async (event) => {
  event.preventDefault();
  const text = $('draft').value.trim();
  if (!text || !state.open) return;
  const editing = state.editing;
  const id = state.open.id;
  typing.stop();
  $('draft').value = '';
  grow();
  if (editing) {
    stopEditing();
    if (!(await attempt(() => call('edit', { id: editing, text })))) $('draft').value = text;
    return;
  }
  // Müzik komutu herkesin gördüğü bir mesaj değildir; odaya gider.
  if (state.open.pomodoro && RoomMusic.isCommand(text)) {
    const error = await room.music.command(id, text);
    if (state.open?.id === id) $('chat-error').textContent = error;
    if (error && !$('draft').value) { $('draft').value = text; grow(); }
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
$('draft').addEventListener('input', () => { if (state.open && !state.editing) typing.typed(state.open.id, $('draft').value); });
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
  if (!chat.direct) {
    const { text, tone, banner, action } = groupTrust(chat);
    lock.textContent = text;
    lock.className = `lock ${tone}`;
    $('banner').hidden = !banner;
    $('banner').className = tone === 'ok' ? 'banner calm' : 'banner';
    $('banner-text').textContent = banner ?? '';
    $('banner-go').textContent = action ?? 'İncele';
    return;
  }
  const text = {
    trusted: 'Uçtan uca şifreli', none: 'Şifreli cihazı yok',
    newDevice: 'Yeni cihaz var', changed: 'Cihazı değişti',
  }[state.trust] ?? 'Uçtan uca şifreli';
  lock.textContent = text;
  lock.className = `lock ${state.trust === 'changed' || state.trust === 'none' ? 'warn' : 'ok'}`;
  const waiting = state.trust === 'changed' || state.trust === 'newDevice' || state.blocked.has(chat.peer);
  $('banner').hidden = !waiting;
  $('banner').className = 'banner';
  $('banner-go').textContent = 'İncele';
  $('banner-text').textContent = state.trust === 'changed'
    ? `${chat.title} başka bir cihaza geçmiş. Güvenlik kodunu karşılaştırıp onaylamadan mesaj gönderilmez.`
    : `${chat.title} onaylamadığın bir cihaz kullanıyor. O cihazdan gelenler onayını bekliyor.`;
}

const openSecurity = () => state.open.direct ? securitySheet() : groupSecuritySheet();
$('chat-lock').addEventListener('click', openSecurity);
$('banner-go').addEventListener('click', () => state.open.direct ? securitySheet() : groupBannerAction());

/** `done` verilirse onaydan sonra sohbet yerine o sürer: grup üyesi onaylanıyordur. */
async function securitySheet({ peer, title, done } = state.open) {
  const chat = state.open;
  let view;
  try { view = await call('security', { userId: peer }); } catch (e) { return notice('Güvenlik bilgisi alınamadı', message(e)); }
  const pending = view.devices.filter((d) => !d.trusted).map((d) => d.curve25519);
  sheet(`${title} ile güvenlik`,
    view.safetyNumber ? el('p', { textContent: 'Bu kodu yüz yüze ya da telefonda karşılaştırın. İki tarafta aynıysa araya kimse girmemiştir.' }) : null,
    view.safetyNumber ? el('div', { className: 'code', textContent: view.safetyNumber }) : el('p', { textContent: 'Karşı tarafın şifreli mesaj alabilen bir cihazı yok.' }),
    ...view.devices.map((d) => device(d, d.trusted ? 'Güveniliyor' : 'Onay bekliyor')),
    actions(pending.length ? el('button', {
      className: 'primary', textContent: pending.length > 1 ? 'Kod aynı, cihazlara güven' : 'Kod aynı, cihaza güven',
      on: {
        click: async () => {
          try { await call('trustDevices', { userId: peer, curves: pending }); } catch (e) { return notice('Onaylanamadı', message(e)); }
          state.blocked.delete(peer);
          $('sheet').close();
          await call('sync').catch(() => {});
          await loadMessages();
          if (done) return done();
          checkTrust(chat);
        },
      },
    }) : null));
}

const device = (d, note, ...buttons) => el('div', { className: 'device' },
  el('div', { textContent: d.label }, el('small', { textContent: note })), ...buttons);

// ───── Kendi cihazlarım ─────

async function checkOwnDevices() {
  const waiting = await call('ownDevicesWaiting').catch(() => null);
  if (waiting !== null) $('own-device').hidden = !waiting;
}
$('own-device-go').addEventListener('click', () => ownDeviceSheet());

const removeOwnDevice = (d, then) => confirmSheet('Cihazı kaldır',
  `${d.label} hesabından çıkarılır, oturumu kapanır ve şifreli gruplarının anahtarı yenilenir. O cihaz aynı kayıtla geri dönemez.`, 'Kaldır', async () => {
    await call('removeOwnDevice', { deviceId: d.deviceId });
    checkOwnDevices();
    then();
  });

/** İki cihazda da aynı ekran, aynı kod ve tek onay: hangisinin eski olduğu sorulmaz. */
async function ownDeviceSheet(approved) {
  let view;
  try { view = await call('security', { userId: state.me.id }); } catch (e) { return notice('Cihazların alınamadı', message(e)); }
  checkOwnDevices();
  const waiting = view.devices.filter((d) => !d.trusted && !d.thisDevice);
  if (!waiting.length) {
    return notice('Cihazların', approved
      ? `${approved} onaylandı. Öbür cihazında da bu kodu onayladıysan mesajların ikisine birden gelir; onaylamadıysan orada da "İncele"ye dokun.`
      : 'Onay bekleyen cihazın yok.');
  }
  sheet('Bu cihaz senin mi?',
    el('p', { textContent: 'Öbür cihazında da Mimir\'i aç. Orada aynı kod görünüyorsa iki cihazda da onayla.' }),
    ...waiting.flatMap((d) => [
      el('h3', { textContent: d.label }),
      d.code ? el('div', { className: 'code', textContent: d.code }) : null,
      el('div', { className: 'pair' },
        el('button', {
          className: 'danger', textContent: 'Benim değil, kaldır', on: { click: () => removeOwnDevice(d, () => ownDeviceSheet()) },
        }),
        el('button', {
          className: 'primary', textContent: 'Kodlar aynı, onayla', disabled: !d.code, on: {
            click: async () => {
              try { await call('approveOwnDevice', { deviceId: d.deviceId, curve25519: d.curve25519 }); } catch (e) { return notice('Onaylanamadı', message(e)); }
              state.blocked.delete(state.me.id);
              call('sync').catch(() => {});
              ownDeviceSheet(d.label);
            },
          },
        })),
    ]),
    el('p', { className: 'quiet', textContent: 'Öbür cihazında kod görünmüyorsa oradaki Mimir\'i güncelle. Tanımadığın cihazı kaldır ve parolanı değiştir.' }),
    actions());
}

// ───── Grup bilgisi ─────

$('chat-info').addEventListener('click', () => groupSheet());

const ROLES = { Owner: 'Grubun sahibi', Admin: 'Yönetici', Member: 'Üye' };

async function groupSheet() {
  const chat = state.open;
  let group;
  try { group = await call('group', { conversationId: chat.id }); } catch (e) { return notice('Grup bilgisi alınamadı', message(e)); }
  const mine = group.members.find((m) => m.userId === state.me.id)?.role;
  const manages = mine === 'Owner' || mine === 'Admin';
  const refresh = async () => {
    state.conversations = await call('conversations');
    followOpen();
    renderList();
  };
  const settle = async () => {
    await refresh();
    if (state.open?.id === chat.id) groupSheet();
  };
  const run = (command, args = {}) => async () => {
    try {
      await call(command, { conversationId: chat.id, ...args });
    } catch (e) { return e?.code === 'needsApproval' ? groupSecuritySheet(chat) : notice('İşlem yapılamadı', groupMessage(e)); }
    await settle();
  };
  const row = (name, note, ...buttons) => el('div', { className: 'device' },
    el('div', { textContent: name }, el('small', { textContent: note })), ...buttons);

  const name = el('input', { value: group.name ?? '', ariaLabel: 'Grubun adı', maxLength: 100, required: true });
  const rename = el('form', {
    className: 'invite', on: { submit: (event) => { event.preventDefault(); if (name.value.trim()) run('renameGroup', { name: name.value.trim() })(); } },
  }, name, el('button', { textContent: 'Adı kaydet' }));
  const inside = new Set(group.members.map((m) => m.userId));
  const others = state.friends.filter((f) => !inside.has(f.userId));
  const alone = group.members.length === 1;

  sheet(group.name ?? 'Grup',
    manages ? rename : null,
    row('Şifreleme', groupTrust(chat).text, el('button', { textContent: 'Güvenlik', on: { click: () => groupSecuritySheet(chat) } })),
    el('h3', { textContent: `Üyeler (${group.members.length})` }),
    ...group.members.map((m) => row(m.userId === state.me.id ? `${m.username} (sen)` : m.username, ROLES[m.role] ?? m.role,
      manages && m.role !== 'Owner' && m.userId !== state.me.id ? el('button', {
        className: 'danger', textContent: 'Çıkar',
        on: { click: () => confirmSheet('Üyeyi çıkar', `${m.username} gruptan çıkarılır ve yeni mesajları göremez.`, 'Çıkar', run('removeMember', { userId: m.userId })) },
      }) : null)),
    manages && others.length ? el('h3', { textContent: 'Üye ekle' }) : null,
    ...(manages ? others.map((f) => row(f.username, 'Arkadaşın', el('button', { textContent: 'Ekle', on: { click: () => addGroupMember(chat, f, settle) } }))) : []),
    actions(
      alone ? null : el('button', {
        className: 'danger', textContent: 'Gruptan çık',
        on: { click: () => confirmSheet('Gruptan çık', mine === 'Owner'
          ? 'Grup diğerleriyle sürer, sahipliği başka bir üyeye geçer. Bu gruptaki mesajlar senin cihazlarından silinir.'
          : 'Bu gruptaki mesajlar senin cihazlarından silinir.', 'Çık', run('leaveGroup')) },
      }),
      mine === 'Owner' ? el('button', {
        className: 'danger', textContent: 'Grubu sil',
        on: { click: () => confirmSheet('Grubu sil', `“${group.name}” ve bütün mesajları herkes için silinir. Geri alınamaz.`, 'Herkes için sil', run('deleteGroup')) },
      }) : null));
}

// ───── Hesap ─────

function passwordSheet() {
  const field = (label, autocomplete) => el('input', { type: 'password', placeholder: label, ariaLabel: label, autocomplete, required: true, maxLength: 72 });
  const current = field('Şu anki parolan', 'current-password');
  const next = field('Yeni parola (en az 8 karakter)', 'new-password');
  const again = field('Yeni parola, tekrar', 'new-password');
  next.minLength = 8;
  const error = el('p', { className: 'error' });
  const go = el('button', { className: 'primary', textContent: 'Değiştir' });
  go.setAttribute('form', 'password-form');
  const form = el('form', {
    id: 'password-form', className: 'invite', on: {
      submit: async (event) => {
        event.preventDefault();
        if (next.value !== again.value) { error.textContent = 'Yeni parolalar aynı değil.'; return; }
        go.disabled = true;
        try {
          await call('changePassword', { current: current.value, new: next.value });
          notice('Parola değişti', 'Diğer cihazların yeni parolayla yeniden giriş yapmalı.');
        } catch (e) { error.textContent = message(e); } finally { go.disabled = false; }
      },
    },
  }, current, next, again, error);
  sheet('Parola değiştir', form, actions(go));
  current.focus();
}

function deleteAccountSheet() {
  const password = el('input', { type: 'password', placeholder: 'Parolan', ariaLabel: 'Parolan', autocomplete: 'current-password', required: true, maxLength: 72 });
  const error = el('p', { className: 'error' });
  const go = el('button', { className: 'danger', textContent: 'Hesabımı kalıcı olarak sil' });
  go.setAttribute('form', 'delete-form');
  const form = el('form', {
    id: 'delete-form', className: 'invite', on: {
      submit: async (event) => {
        event.preventDefault();
        go.disabled = true;
        error.textContent = '';
        try {
          await call('deleteAccount', { password: password.value });
          await voice.leave().catch(() => {});
          location.reload();
        } catch (e) { error.textContent = message(e); go.disabled = false; }
      },
    },
  }, password, error);
  sheet('Hesabı sil',
    el('p', { textContent: 'Bu işlem geri alınamaz. Profilin, arkadaşların, ders ve odak kayıtların, teslim edilmemiş mesajların ve bu bilgisayardaki bütün sohbetler silinir. Gruplardan çıkarsın; sahibi olduğun grup başka bir üyeye geçer.' }),
    el('p', { className: 'quiet', textContent: 'Karşındakilerin cihazına ulaşmış mesajlar onlarda kalır; adın yerine “Silinmiş hesap” yazar. Sunucunun yedeklerindeki eski kayıtlar, yedekler yenilendikçe silinir.' }),
    form, actions(go));
  password.focus();
}

function friendsSheet() {
  sheet('Arkadaşların',
    state.friends.length ? null : el('p', { className: 'quiet', textContent: 'Henüz arkadaşın yok.' }),
    ...state.friends.map((f) => el('div', { className: 'device' }, el('div', { textContent: f.username }), el('button', {
      className: 'danger', textContent: 'Çıkar',
      on: { click: () => confirmSheet('Arkadaşlıktan çıkar', `${f.username} listenden çıkar. Var olan sohbetiniz durur; yeni grup kurarken onu ekleyemezsin.`, 'Çıkar', async () => {
        await call('removeFriend', { userId: f.userId });
        await loadPeople();
        friendsSheet();
      }) },
    }))), actions());
}

function friendKeyPart(key) {
  if (!key) return [];
  const renew = () => confirmSheet('Anahtarı yenile', 'Eski anahtarı bilen kimse artık seni ekleyemez. Arkadaşların ve bekleyen istekler değişmez.', 'Yenile', async () => {
    state.me.friendKey = await call('regenerateFriendKey');
    $('open-account').click();
  });
  return [el('p', { textContent: 'Arkadaşlık anahtarın. Seni eklemek isteyene bunu ver:' }), el('div', { className: 'code', textContent: key }),
    el('div', { className: 'pair' }, el('button', { textContent: 'Bağlantı ya da QR oluştur', on: { click: () => friendCodeSheet() } }),
      el('button', { textContent: 'Anahtarı yenile', on: { click: renew } }))];
}

function privacyPart(account) {
  if (!account) return [el('p', { className: 'quiet', textContent: 'Bağlantı yok, ayarlar gösterilemiyor.' })];
  const error = el('p', { className: 'error' });
  const option = (name, title, text) => {
    const box = el('input', { type: 'checkbox', checked: account[name], on: { change: async () => {
      error.textContent = '';
      box.disabled = true;
      try {
        await call('setPrivacy', { shareLastSeen: null, shareReadReceipts: null, [name]: box.checked });
      } catch (e) { box.checked = !box.checked; error.textContent = message(e); } finally { box.disabled = false; }
    } } });
    return el('label', { className: 'pick' }, box, el('span', {}, title, el('small', { textContent: text })));
  };
  return [
    option('shareLastSeen', 'Son görülme ve çevrimiçi', 'Kapalıyken arkadaşların ne zaman çevrimiçi olduğunu görmez; sunucu da saklamaz.'),
    option('shareReadReceipts', 'Okundu bilgisi', 'Kapalıyken mesajları okuduğun karşı tarafa bildirilmez.'), error];
}

async function friendCodeSheet(faceToFace) {
  let code = null;
  if (faceToFace !== undefined) {
    try { code = await call('createFriendCode', { faceToFace }); } catch (e) { return notice('Kod oluşturulamadı', message(e)); }
  }
  sheet('Arkadaş çağır',
    el('p', { className: 'friend-code', textContent: 'Yan yanaysanız QR\'ı okutun, hemen arkadaş olursunuz. Uzaktaysa bağlantı gönder; kullanınca sana istek düşer.' }),
    code?.qr.length ? qrPicture(code.qr) : null,
    code && !code.qr.length ? el('div', { className: 'code token', textContent: code.url }) : null,
    code ? el('p', { className: 'quiet', textContent: `Tek kullanımlık, ${code.qr.length ? '5 dakika' : '24 saat'} geçerli.${code.qr.length ? ' Yenisini üretince bu geçersiz olur.' : ''}` }) : null,
    el('div', { className: 'pair' }, el('button', { textContent: 'QR göster', on: { click: () => friendCodeSheet(true) } }),
      el('button', { textContent: 'Bağlantı oluştur', on: { click: () => friendCodeSheet(false) } })),
    actions(code && !code.qr.length ? el('button', { className: 'primary', textContent: 'Kopyala', on: { click: async (event) => {
      const button = event.currentTarget;
      await navigator.clipboard.writeText(code.url).then(() => { button.textContent = 'Kopyalandı'; }, () => { button.textContent = 'Bağlantıyı seçip kopyala'; });
    } } }) : null));
}

const story = new StoryPlayer(() => ({ id: state.me.id }));
story.onleave = () => { if ($('sheet').open) $('sheet').querySelector('.storycard')?.replaceWith(story.entry()); };
$('open-account').addEventListener('click', async () => {
  const me = state.me;
  // İkisi de yalnızca bağlantı varken görünür.
  const [own, account] = await Promise.all([call('security', { userId: me.id }), call('profile')].map((asked) => asked.catch(() => null)));
  sheet('Profil',
    profile(me.username),
    story.entry(),
    el('p', { className: 'quiet', textContent: 'Fotoğrafını yalnızca arkadaşların görür. Mesajların gibi cihazında şifrelenir, sunucu açamaz.' }),
    ...friendKeyPart(account?.friendKey ?? me.friendKey),
    el('h3', { textContent: 'Görünüm' }), themePicker(),
    el('h3', { textContent: 'Gizlilik' }), ...privacyPart(account),
    el('h3', { textContent: 'Cihazların' }),
    own ? null : el('p', { className: 'quiet', textContent: 'Bağlantı yok, cihazlar gösterilemiyor.' }),
    ...(own?.devices ?? []).map((d) => device(d,
      d.thisDevice ? 'Bu bilgisayar' : d.trusted ? 'Onaylı' : 'Onayını bekliyor',
      d.thisDevice || d.trusted ? null : el('button', { textContent: 'İncele', on: { click: () => ownDeviceSheet() } }),
      d.thisDevice || !d.trusted ? null : el('button', { className: 'danger', textContent: 'Kaldır', on: { click: () => removeOwnDevice(d, () => $('open-account').click()) } }))),
    actions(el('button', { textContent: 'Arkadaşlar', on: { click: friendsSheet } }),
      el('button', { textContent: 'Parola değiştir', on: { click: passwordSheet } }),
      me.isAdmin ? el('button', { textContent: 'Yönetim', on: { click: () => adminSheet() } }) : null, el('button', {
      className: 'danger', textContent: 'Çıkış yap',
      on: {
        click: () => confirmSheet('Çıkış yap', 'Bu bilgisayardaki mesajlar kalıcı olarak silinir. Telefonundakiler durur.', 'Çık ve sil', async () => {
          await voice.leave();
          await call('logout');
          location.reload();
        }),
      },
    }), el('button', { className: 'danger', textContent: 'Hesabı sil', on: { click: deleteAccountSheet } })));
});

// ───── Yönetim ─────

const until = (ms) => new Date(ms).toLocaleDateString('tr-TR', { day: 'numeric', month: 'long' });

async function adminSheet(created) {
  let pending, invitations, monitor;
  try {
    [pending, invitations, monitor] = await Promise.all([call('pendingUsers'), call('invitations'), call('monitorUrl').catch(() => null)]);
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
    monitor ? el('h3', { textContent: 'Sunucu izleme' }) : null,
    monitor ? row('Grafana', 'Tarayıcıda açılır, VPN gerekir', el('button', {
      textContent: 'Aç', on: { click: () => invoke('monitor').catch((e) => notice('Pano açılamadı', message(e))) },
    })) : null,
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
  sheet('Kişi ekle', el('button', { textContent: 'Kendi bağlantını ya da QR\'ını oluştur', on: { click: () => friendCodeSheet() } }), el('p', { textContent: 'Karşı tarafın verdiği anahtarı ya da davet bağlantısını yapıştır.' }), form, actions(go));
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
        error.textContent = '';
        go.disabled = true;
        try {
          const id = await call('createGroup', { name: name.value.trim(), members, pomodoro: pomodoro.checked });
          state.conversations = await call('conversations');
          $('sheet').close();
          await openChat(id);
        } catch (e) { error.textContent = groupMessage(e); } finally { go.disabled = false; }
      },
    },
  }, name, el('label', { className: 'pick' }, pomodoro, el('span', {}, icon('kuyu'), 'Pomodoro grubu',
    el('small', { textContent: 'Ortak sayaç, hep açık çalışma odası ve haftalık yarış' }))),
  el('div', { className: 'picks' }, ...people.map((p) => el('label', { className: 'pick' }, p.box, p.name))),
  el('p', { className: 'quiet', textContent: 'Grup baştan uçtan uca şifreli açılır. Uygulaması eski olan üye, güncelleyince kendiliğinden katılır.' }), error);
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
  ring.update(payload);
  room.update(payload);
  switch (payload.type) {
    case 'online': $('net').textContent = ''; loadPeople(); loadPhotos(); break;
    case 'offline': typing.forget(); offline(payload.message); break;
    case 'signedOut': location.reload(); break;
    case 'deviceRemoved': await voice.leave().catch(() => {}); location.reload(); break;
    case 'devices': checkOwnDevices(); break;
    case 'friends': loadPeople(); loadPhotos(); break;
    case 'typing': typing.heard(payload); break;
    case 'friendCode':
      // Kendi QR'ına bakan kişi pencereyi kapatmadan görür; başka bir işin penceresi bozulmaz.
      if (!$('sheet').open || $('sheet').querySelector('.friend-code')) notice('Kodun kullanıldı', payload.friends
        ? `${payload.username} artık arkadaşın.` : `${payload.username} sana istek gönderdi. Soldaki listeden yanıtlayabilirsin.`);
      break;
    case 'call':
      state.calls.set(payload.state.conversationId, payload.state.participants);
      renderCall();
      renderList();
      break;
    case 'changed':
      payload.blocked.forEach((user) => state.blocked.add(user));
      state.conversations = await call('conversations');
      followOpen();
      renderList();
      if (state.open) { await loadMessages(); renderTrust(); }
      if (state.open && !state.open.direct && groupUnsettled(state.open, payload.blocked)) checkGroup();
      if (payload.received) loadPeople();
  }
});

window.addEventListener('focus', () => { if (state.open && !$('talk').hidden) markRead(state.open.id); });
window.addEventListener('keydown', (event) => {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k' && state.me) {
    event.preventDefault();
    fold(false);
    $('search').select();
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'b' && state.me && !document.querySelector('dialog[open]')) {
    event.preventDefault();
    fold(!$('app').classList.contains('folded'));
  }
});

function fold(folded) {
  $('app').classList.toggle('folded', folded);
  $('list-open').hidden = !folded;
  localStorage.setItem('liste-kapali', folded ? '1' : '0');
}
$('list-close').addEventListener('click', () => { fold(true); $('list-open').focus({ preventScroll: true }); });
$('list-open').addEventListener('click', () => { fold(false); $('list-close').focus({ preventScroll: true }); });
fold(localStorage.getItem('liste-kapali') === '1');

// Büyük kuyu resmi yoksa ödüldeki küçük olanı yeter.
for (const well of document.querySelectorAll('.well')) {
  well.addEventListener('error', () => { well.src = 'odul/kuyu.webp'; }, { once: true });
  if (well.complete && !well.naturalWidth) well.src = 'odul/kuyu.webp';
}

boot();
checkVersion();
