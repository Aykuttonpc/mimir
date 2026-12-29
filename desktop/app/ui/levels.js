'use strict';

/* Pomodoro odasında seviye, günlük hedef, seri ve rozetler. Puanı sunucu hesaplar; burada yalnızca gösterilir. */
class LevelPanel {
  /** save(dakika): hedefi kaydeder, olmazsa hata metnini döner. */
  constructor(host, save) {
    this.host = host;
    this.save = save;
    this.card = el('div', { className: 'levelcard' });
    this.today = el('div', { className: 'daygoal' });
    this.dialog = el('dialog', { className: 'roomsheet' });
    this.ladder = el('ol', { className: 'badges' });
    this.goalButton = el('button', { on: { click: () => this.#goalForm() } });
    this.badgeButton = el('button', { on: { click: () => this.#guide() } });
    this.node = el('div', { className: 'levels', hidden: true }, el('h3', { textContent: 'Seviyen' }), this.card, this.today,
      el('div', { className: 'tools' }, this.goalButton, this.badgeButton),
      el('h3', { textContent: 'Bütün seviyeler' }), this.ladder, this.dialog);
    this.news = el('div', { className: 'levelnews', hidden: true });
    this.news.setAttribute('role', 'status');
  }

  /** extra: son yanıttan beri süren odağın saniyesi. */
  render(state, extra) {
    const levels = this.levels = state.levels;
    // Eski sunucu bu alanı göndermez.
    this.node.hidden = !levels;
    if (!levels) return;
    const { mine, ladder } = levels;
    const tier = ladder[mine.level - 1];
    const next = ladder[mine.level];
    const number = (n) => n.toLocaleString('tr-TR');
    this.card.replaceChildren(icon(tier.icon), el('div', {},
      el('strong', { textContent: `${mine.level}. seviye: ${tier.name}` }),
      this.#bar(next ? (mine.points - mine.levelPoints) / (next.points - mine.levelPoints) : 1, 'Sonraki seviyeye ilerleme'),
      el('small', { textContent: next ? `${number(mine.points)} puan. ${next.name} için ${number(next.points - mine.points)} puan daha.` : `${number(mine.points)} puan. En üst seviyedesin.` })));

    const seconds = mine.todaySeconds + (state.seated ? extra : 0);
    const goal = mine.goalMinutes * 60;
    const streak = mine.streakDays ? el('span', { className: 'streak' }, icon('ates'), `${mine.streakDays} gün üst üste`) : null;
    const later = mine.tomorrowGoalMinutes;
    const notes = [
      mine.goalDone ? `Günlük hedef tamam, +${mine.goalBonus} puan.` : goal ? `Hedefini tamamlayınca +${mine.goalBonus} puan.` : 'Günlük hedef seç, tamamladığın gün bonus puan al.',
      later == null ? '' : later ? `Yarından başlayarak hedefin ${duration(later * 60)}.` : 'Yarından başlayarak hedefin yok.',
      !levels.weekGoalMinutes ? '' : levels.weekDone ? `Grup bu haftanın hedefini tamamladı.` : `Grup bu hafta ${duration(levels.weekGoalMinutes * 60)} çalışırsa katılanlara +${levels.weekBonus} puan.`,
    ].filter(Boolean);
    this.today.replaceChildren(
      el('p', { className: 'daynow' }, el('span', { textContent: goal ? `Bugün ${duration(seconds)} / ${duration(goal)}` : `Bugün ${duration(seconds)}` }), streak),
      ...(goal ? [this.#bar(seconds / goal, 'Günlük hedef')] : []),
      ...notes.map((textContent) => el('small', { textContent })));
    this.goalButton.textContent = goal || later ? 'Hedefi değiştir' : 'Günlük hedef seç';
    this.badgeButton.textContent = `Nasıl çalışır? Rozetler (${mine.badges.filter((b) => b.earned).length}/${mine.badges.length})`;
    this.ladder.replaceChildren(...ladder.map((t, i) => LevelPanel.#row(t, i + 1 === mine.level ? 'here' : i < mine.level ? '' : 'locked', `${i + 1}. ${t.name}`,
      i + 1 === mine.level ? 'Buradasın' : i < mine.level ? `${number(t.points)} puan, geçtin` : `${number(t.points)} puan, ${number(t.points - mine.points)} kaldı`)));
    this.#announce(mine, tier);
  }

  static #row(item, className, title, text) { return el('li', { className }, icon(item.icon), el('strong', { textContent: title }), el('small', { textContent: text })); }

  /** Yarış satırında kişinin seviyesi ve serisi. */
  mark(racer) {
    const member = this.levels?.members.find((m) => m.userId === racer.userId);
    const days = member?.streakDays ?? racer.streakDays;
    return [
      member && el('span', { className: 'lv', title: this.levels.ladder[member.level - 1].name, textContent: `Sv. ${member.level}` }),
      days > 1 ? el('span', { className: 'streak' }, icon('ates'), `${days} gün`) : null,
    ];
  }

  #bar(at, label) {
    const share = Math.min(1, Math.max(0, at));
    const bar = el('div', { className: 'bar', role: 'progressbar', ariaLabel: label, ariaValueNow: String(Math.floor(share * 100)) });
    bar.style.setProperty('--at', share);
    return bar;
  }

  // İlk açılışta kutlama yapılmaz: geçmişten gelen seviye yeni kazanılmış değildir.
  #announce(mine, tier) {
    const key = `seviye-${this.host.me.id}`;
    let seen = null;
    try { seen = JSON.parse(localStorage.getItem(key)); } catch { /* Bozuk kayıt ilk açılış sayılır. */ }
    const earned = mine.badges.filter((b) => b.earned);
    const now = JSON.stringify({ level: mine.level, badges: earned.map((b) => b.name) });
    if (seen && JSON.stringify(seen) === now) return;
    localStorage.setItem(key, now);
    if (!Array.isArray(seen?.badges)) return;
    const fresh = earned.filter((b) => !seen.badges.includes(b.name));
    const up = mine.level > seen.level;
    if (!up && !fresh.length) return;
    this.news.replaceChildren(icon(up ? tier.icon : fresh[0].icon),
      el('p', {}, el('strong', { textContent: up ? `${mine.level}. seviyeye çıktın: ${tier.name}` : `Yeni rozet: ${fresh.map((b) => b.name).join(', ')}` }),
        up && fresh.length ? el('small', { textContent: `Yeni rozet: ${fresh.map((b) => b.name).join(', ')}` }) : null),
      el('button', { textContent: 'Tamam', on: { click: () => { this.news.hidden = true; } } }));
    this.news.hidden = false;
  }

  #show(...children) {
    this.dialog.replaceChildren(...children);
    if (!this.dialog.open) this.dialog.showModal();
    // Odak sondaki düğmeye gidince uzun pencere aşağıdan açılırdı.
    this.dialog.scrollTop = 0;
  }

  #close() { return el('button', { type: 'button', textContent: 'Kapat', on: { click: () => this.dialog.close() } }); }

  #goalForm() {
    const { mine } = this.levels;
    const wanted = mine.tomorrowGoalMinutes ?? mine.goalMinutes;
    const input = el('input', { type: 'number', min: 15, max: 600, value: wanted || 50, required: true, inputMode: 'numeric' });
    const error = el('p', { className: 'error', role: 'alert' });
    const save = async (minutes) => {
      error.textContent = await this.save(minutes);
      if (!error.textContent) this.dialog.close();
    };
    this.#show(el('form', { on: { submit: (e) => { e.preventDefault(); save(Number(input.value)); } } },
      el('h2', { textContent: 'Günlük hedef' }),
      el('div', { className: 'controls' }, ...[25, 50, 100, 200].map((minutes) =>
        el('button', { type: 'button', textContent: duration(minutes * 60), on: { click: () => { input.value = minutes; } } }))),
      el('label', { className: 'field' }, el('span', { textContent: 'Günde kaç dakika odaklanacaksın' }), input),
      el('p', { className: 'quiet', textContent: 'Tamamladığın gün hedefinin beşte biri kadar bonus puan alırsın. Büyüttüğün hedef hemen, küçülttüğün ya da bugün zaten geçtiğin hedef yarından başlayarak geçerli olur.' }),
      error,
      el('div', { className: 'actions' }, wanted ? el('button', { type: 'button', textContent: 'Hedefi kaldır', on: { click: () => save(0) } }) : null,
        this.#close(), el('button', { className: 'primary', textContent: 'Kaydet' }))));
  }

  #guide() {
    const { mine, weekBonus } = this.levels;
    this.#show(el('div', { className: 'guide' },
      el('h2', { textContent: 'Puanlar ve rozetler' }),
      el('h3', { textContent: 'Nasıl puan kazanılır' }),
      el('ul', { className: 'rules' }, ...[
        'Odada geçen her odak dakikası 1 puan. Mola sayılmaz. Süreyi sunucu ölçer, günde en çok 12 saat sayılır.',
        'Günlük hedefini tamamladığın gün, hedefinin beşte biri kadar bonus alırsın.',
        `Grup haftalık hedefini tamamlayınca o hafta en az 25 dakika çalışan herkes ${weekBonus} puan alır. Birkaç grupta olsan da haftada bir kez.`,
        'Panodaki bir işin üzerinde en az 10 dakika çalışıp bitirirsen 10 puan alırsın, günde en çok 5 iş.',
        'En az 15 dakika çalıştığın her gün serini uzatır, bir gün boş geçersen seri sıfırlanır. Seri ve rozetler puan vermez.',
        'Puanın birikir, seviyen düşmez. Seviyen bütün odalarda aynıdır, eski çalışmaların da sayılır.',
        'Grup arkadaşların seviyeni ve serini görür. Hedefin ve rozet listen yalnızca sana görünür.',
      ].map((textContent) => el('li', { textContent }))),
      el('h3', { textContent: 'Rozetler' }),
      el('ul', { className: 'badges' }, ...mine.badges.map((b) => LevelPanel.#row(b, b.earned ? '' : 'locked', b.name, b.earned ? `${b.text}. Kazandın.` : b.text))),
      mine.bestStreakDays > 1 ? el('p', { className: 'quiet', textContent: `En uzun serin ${mine.bestStreakDays} gün.` }) : null,
      el('div', { className: 'actions' }, this.#close())));
  }
}
