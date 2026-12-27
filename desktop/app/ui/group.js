'use strict';

// Şifreli grupların ekranları (ADR-028). Kararı çekirdek verir; burası durumu gösterir ve onay ister.

const GROUP_ERRORS = {
  needsApproval: 'Gruptaki birinin yeni ya da değişmiş bir cihazı var. Önce onu onayla.',
  noDevices: 'Bu kişinin şifreli mesaj alabilen bir cihazı yok. Uygulamaya girince eklenebilir.',
};
const groupMessage = (e) => GROUP_ERRORS[e?.code] ?? message(e);

const SERVER_SEES = 'Grubun adı, üyeleri, mesajların ne zaman ve kimden geldiği, aramada kimlerin olduğu ve Pomodoro odası sunucuya görünür.';

/** Açık grubun durumu; ağ yokken null kalır ve yalnızca bilinen yazılır. */
async function checkGroup(chat = state.open) {
  if (!chat || chat.direct) return;
  const view = await call('groupSecurity', { conversationId: chat.id }).catch(() => null);
  if (!view || state.open?.id !== chat.id) return;
  state.guard = view;
  renderTrust();
}

/** Bu cihazın anahtarı kesin değilse ya da biri onay bekliyorsa her haberde yeniden sorulur. */
function groupUnsettled(chat, blocked) {
  const view = state.guard;
  return !view || view.encrypted !== chat.encrypted || (view.encrypted && !view.joined)
    || view.members.some((m) => m.needsApproval || m.left || m.waiting) || blocked.length > 0;
}

function groupTrust(chat) {
  const view = state.guard;
  if (!chat.encrypted) {
    return {
      text: 'Uçtan uca şifreli değil', tone: 'plain',
      banner: view?.canEncrypt ? 'Bu grup uçtan uca şifreli değil. Bütün üyeler hazır.' : null,
      action: 'Şifrelemeyi aç',
    };
  }
  if (view && !view.joined) return { text: 'Anahtar bekleniyor', tone: 'warn', banner: view.text };
  const waiting = view?.members.filter((m) => m.needsApproval) ?? [];
  if (!waiting.length) {
    const late = view?.members.filter((m) => m.waiting).map((m) => m.username).join(', ');
    return { text: 'Mesajlar uçtan uca şifreli', tone: 'ok', banner: late ? `Uygulamasını güncelleyince katılacak: ${late}.` : null };
  }
  const names = waiting.map((m) => m.userId === state.me.id ? 'kendi cihazın' : m.username).join(', ');
  return {
    text: 'Onay bekleyen cihaz var', tone: 'warn',
    banner: `Onayını bekleyen cihaz var: ${names}. Onaylayana kadar bu gruba yazamayabilirsin, o cihazdan gelenler de bekler.`,
  };
}

function groupMemberNote(view, m) {
  if (m.left) return 'Gruptan ayrıldı. Sıradaki mesajdan önce anahtar yenilenir.';
  if (m.needsApproval) return 'Cihazı onayını bekliyor';
  if (!view.encrypted) {
    const blocker = view.blockers.find((b) => b.username === m.username);
    if (!blocker) return 'Hazır';
    return blocker.label ? `${blocker.label}: uygulama güncellenmeli` : 'Henüz hiçbir cihazda oturumu yok';
  }
  if (m.waiting) return 'Uygulamasını güncelleyince katılacak';
  return m.devices ? `Mesajları ${m.devices} cihazda okuyabilir` : 'Mesajları henüz okuyamıyor';
}

/** Uyarı şeridindeki düğme: şifreleme açılabiliyorsa doğrudan onayına gider. */
function groupBannerAction(chat = state.open) {
  const view = state.guard;
  if (!chat.encrypted && view?.canEncrypt && !view.members.some((m) => m.needsApproval)) return confirmEncrypt(chat, view);
  groupSecuritySheet(chat);
}

async function groupSecuritySheet(chat = state.open) {
  let view;
  try { view = await call('groupSecurity', { conversationId: chat.id }); } catch (e) { return notice('Güvenlik bilgisi alınamadı', groupMessage(e)); }
  if (state.open?.id === chat.id) { state.guard = view; renderTrust(); }
  const back = () => groupSecuritySheet(chat);
  const waiting = view.members.some((m) => m.needsApproval);

  sheet(`${chat.title}: güvenlik`,
    el('p', { className: view.encrypted && view.joined ? 'safe' : '', textContent: view.text }),
    el('h3', { textContent: view.encrypted ? 'Mesajları okuyabilenler' : 'Üyeler' }),
    ...view.members.map((m) => el('div', { className: 'device' },
      el('div', { textContent: m.userId === state.me.id ? `${m.username} (sen)` : m.username },
        el('small', { textContent: groupMemberNote(view, m) })),
      m.needsApproval ? el('button', { textContent: 'İncele', on: { click: () => approveMember(m, back) } }) : null)),
    el('p', { className: 'quiet', textContent: SERVER_SEES }),
    actions(
      view.canReset ? el('button', { className: 'danger', textContent: 'Şifrelemeyi baştan kur', on: { click: () => confirmReset(chat, view) } }) : null,
      view.canEncrypt ? el('button', { className: 'primary', textContent: 'Şifrelemeyi aç', disabled: waiting, on: { click: () => confirmEncrypt(chat, view) } }) : null));
}

/** Kendi yeni cihazın hesap ekranından, başkasınınki güvenlik koduyla onaylanır. */
function approveMember(m, done) {
  if (m.userId === state.me.id) $('open-account').click();
  else securitySheet({ peer: m.userId, title: m.username, done });
}

async function groupDecision(title, command, chat) {
  try {
    await call(command, { conversationId: chat.id });
  } catch (e) {
    if (e?.code === 'needsApproval') return groupSecuritySheet(chat);
    return notice(title, groupMessage(e));
  } finally {
    state.conversations = await call('conversations');
    followOpen();
    renderList();
    await loadMessages();
  }
  groupSecuritySheet(chat);
}

function busyButton(label, className, run) {
  const go = el('button', { className, textContent: label });
  go.addEventListener('click', async () => {
    go.disabled = true;
    go.textContent = 'Bekle…';
    await run();
  });
  return go;
}

function confirmEncrypt(chat, view) {
  const names = view.members.map((m) => m.userId === state.me.id ? 'sen' : m.username).join(', ');
  sheet('Şifrelemeyi aç',
    el('p', { textContent: `Grup şu kişilerle şifrelenecek: ${names}.` }),
    el('p', { textContent: 'Bundan sonraki mesajları yalnızca onların cihazları okuyabilir. Önceki mesajlar şifresiz gönderilmişti, öyle kalır.' }),
    el('p', { textContent: 'Bu geri alınamaz. Eski sürüm kullanan bir cihaz, güncellenene kadar bu grupta yazamaz ve okuyamaz.' }),
    actions(busyButton('Şifrelemeyi aç', 'primary', () => groupDecision('Şifreleme açılamadı', 'encryptGroup', chat))));
}

function confirmReset(chat, view) {
  const names = view.members.filter((m) => !m.left).map((m) => m.userId === state.me.id ? 'sen' : m.username).join(', ');
  sheet('Şifrelemeyi baştan kur',
    el('p', { textContent: `Grup yeni bir anahtarla yeniden kurulur. İçinde olacaklar: ${names}.` }),
    el('p', { textContent: 'Yalnızca grupta mesajlar açılmıyorsa gerekir. Henüz okunmamış mesajlar bir daha açılamayabilir.' }),
    actions(busyButton('Baştan kur', 'danger', () => groupDecision('Baştan kurulamadı', 'resetGroup', chat))));
}

async function addGroupMember(chat, friend, done) {
  try {
    await call('addMembers', { conversationId: chat.id, userIds: [friend.userId] });
  } catch (e) {
    if (e?.code === 'needsApproval') {
      const view = await call('security', { userId: friend.userId }).catch(() => null);
      // Onay bekleyen, eklenecek kişi değil gruptaki biri de olabilir.
      if (view?.devices.some((d) => !d.trusted)) return approveMember(friend, () => addGroupMember(chat, friend, done));
      return groupSecuritySheet(chat);
    }
    return notice('Üye eklenemedi', groupMessage(e));
  }
  await done();
}
