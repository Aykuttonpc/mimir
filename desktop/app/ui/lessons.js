'use strict';

/* Kişinin dersleri ve hedefleri. Listeyi yalnızca sahibi görür; süreyi sunucu ölçer, tik puan vermez. */
class LessonPanel {
  /** run(eylem, değer): sunucuya yazar, olmazsa hata metnini döner. */
  constructor(host, run) {
    this.host = host;
    this.run = run;
    this.groups = new Map();
    this.note = el('p', { className: 'quiet' });
    this.error = el('p', { className: 'error', role: 'alert' });
    this.news = el('p', { role: 'status' });
    this.undo = el('button', { textContent: 'Geri al' });
    this.last = el('div', { className: 'lessonnews', hidden: true }, this.news, this.undo);
    this.empty = el('div', { className: 'lessonempty' }, icon('kuyu'),
      el('p', { textContent: 'Henüz ders yok. Bir ders ekle, altına bitirmek istediklerini yaz, bitirdikçe tikle.' }));
    this.list = el('div', { className: 'lessonlist' });
    this.add = this.#adder('Yeni ders, ör. Matematik', 'Yeni ders', 60, 'Ders ekle', (name) => {
      const known = new Set(this.lessons.items.map((l) => l.id));
      return this.#do('addLesson', { name }, () => {
        const added = this.lessons.items.find((l) => !known.has(l.id));
        const group = added && this.groups.get(added.id);
        if (!group) return;
        group.node.open = true;
        group.form.field.focus();
      });
    });
    this.full = el('p', { className: 'quiet', hidden: true });
    this.dialog = el('dialog', { className: 'roomsheet', on: { close: () => this.#refocus(...this.opener) } });
    this.node = el('div', { className: 'lessons', hidden: true }, el('h3', { textContent: 'Derslerim ve hedeflerim' }),
      this.note, this.error, this.last, this.empty, this.list, this.add, this.full, this.dialog);
  }

  /** extra: son yanıttan beri süren odağın saniyesi. */
  render(state, extra) {
    const lessons = this.lessons = state.lessons;
    // Eski sunucu bu alanı göndermez.
    this.node.hidden = !lessons;
    if (!lessons) return;
    const pickable = state.seated && (state.phase === 'Idle' || state.phase === 'Focus');
    const drawnFor = JSON.stringify([lessons.items.map((l) => [l.id, l.name]), lessons.tasks, lessons.lessonId, lessons.taskId, state.seated, pickable]);
    // Süre her birkaç saniyede değişir; satırlar yalnızca liste değişince yeniden kurulur.
    if (this.drawnFor !== drawnFor) {
      this.drawnFor = drawnFor;
      this.#draw(state.seated, pickable);
    }
    for (const lesson of lessons.items) {
      const live = state.seated && lessons.lessonId === lesson.id ? extra : 0;
      this.groups.get(lesson.id).time.textContent = lesson.totalSeconds + live
        ? `Bu hafta ${duration(lesson.weekSeconds + live)}, toplam ${duration(lesson.totalSeconds + live)}` : 'Henüz süre yok';
    }
  }

  #draw(seated, pickable) {
    const { items, tasks, lessonId, maxLessons, maxTasks } = this.lessons;
    const focused = this.list.contains(document.activeElement) ? document.activeElement : null;
    const home = focused?.closest('details.lesson');
    this.note.textContent = `Bu listeyi yalnızca sen görürsün. ${!seated ? 'Çalıştığın süreyi derse yazmak için odaya gir.'
      : pickable ? 'Bu turun hedefi yaptığın satır gruba da görünür.' : 'Sıradaki turun hedefini mola bitince seçersin.'}`;
    this.empty.hidden = items.length > 0 || tasks.length > 0;
    this.add.hidden = items.length >= maxLessons;
    this.full.hidden = !this.add.hidden && tasks.length < maxTasks;
    this.full.textContent = tasks.length >= maxTasks ? `En çok ${maxTasks} hedef tutabilirsin. Bitenleri silip yer aç.` : `En çok ${maxLessons} ders ekleyebilirsin.`;

    const rows = [...items, { id: null, name: items.length ? 'Derse bağlı olmayanlar' : 'Hedefler' }];
    for (const id of this.groups.keys()) if (!rows.some((r) => r.id === id)) this.groups.delete(id);
    const nodes = rows.map((row) => {
      const own = tasks.filter((t) => t.lessonId === row.id);
      let group = this.groups.get(row.id);
      if (!group) this.groups.set(row.id, group = this.#group(row.id, row.id === null || items.length <= 3 || row.id === lessonId));
      const open = own.filter((t) => !t.done);
      const done = own.filter((t) => t.done);
      group.name.textContent = row.name;
      group.count.textContent = own.length ? `${done.length}/${own.length} bitti` : '';
      group.form.field.ariaLabel = row.id ? `${row.name} için yeni hedef` : 'Derse bağlı olmayan yeni hedef';
      group.form.hidden = tasks.length >= maxTasks;
      group.open.replaceChildren(...open.map((t) => this.#task(t, pickable)));
      group.done.replaceChildren(...done.map((t) => this.#task(t, false)));
      group.doneTitle.textContent = `Bitenler (${done.length})`;
      group.doneBox.hidden = !done.length;
      const chosen = row.id !== null && row.id === lessonId;
      group.node.classList.toggle('chosen', chosen);
      group.now.hidden = !chosen || !seated;
      if (group.study) {
        group.study.hidden = !seated;
        group.study.textContent = chosen ? 'Bu dersi bırak' : 'Bu derse çalış';
      }
      return group.node;
    });
    // Yerinde duran düğüm yeniden eklenirse yazılmakta olan metnin odağı kaybolur.
    if (nodes.length !== this.list.children.length || nodes.some((n, i) => this.list.children[i] !== n)) this.list.replaceChildren(...nodes);
    if (focused && document.activeElement !== focused && !this.dialog.open) this.#refocus(focused, home);
  }

  /** Satır yeniden kurulunca klavye odağı sayfanın başına düşmesin. */
  #refocus(was, home) {
    const visible = (n) => n?.isConnected && n.checkVisibility();
    const again = was.dataset.key && [...this.list.querySelectorAll('[data-key]')].find((n) => n.dataset.key === was.dataset.key && visible(n));
    const next = again || [was, home?.querySelector('summary'), this.add.field].find(visible);
    next?.focus({ preventScroll: true });
  }

  #group(id, open) {
    const group = {
      name: el('strong'), count: el('span', { className: 'count' }), time: el('small'), now: el('small', { className: 'now', textContent: 'Odak süren bu derse yazılır' }),
      open: el('ul'), done: el('ul'), doneTitle: el('summary'),
      form: this.#adder('Hedef, ör. Türev 20 soru', '', 120, 'Ekle', (text) => this.#do('addTask', { text, lessonId: id })),
    };
    group.doneBox = el('details', { className: 'finished' }, group.doneTitle, group.done,
      el('button', { textContent: 'Bitenleri sil', on: { click: () => this.#ask('Bitenler silinsin mi?', `${group.name.textContent}: biten hedefler listeden kalkar. Çalışma süren değişmez.`, 'Sil', 'clearTasks', { lessonId: id }) } }));
    if (id) {
      group.study = el('button', { className: 'study', on: { click: () => this.#do('pickLesson', { lessonId: this.lessons.lessonId === id ? null : id }) } });
      group.tools = el('div', { className: 'tools' }, group.study, el('button', { textContent: 'Dersi düzenle', on: { click: () => this.#edit(id) } }));
    }
    group.node = el('details', { className: 'lesson', open },
      el('summary', {}, el('span', { className: 'head' }, group.name, group.count), id ? group.time : null, group.now),
      el('div', { className: 'body' }, group.open, group.form, group.doneBox, group.tools));
    return group;
  }

  #task(task, pickable) {
    const chosen = this.lessons.taskId === task.id;
    const tick = el('input', { type: 'checkbox', checked: task.done, on: { change: () => this.#tick(task, tick) } });
    tick.dataset.key = `tik-${task.id}`;
    const pick = pickable && el('button', {
      className: 'pickgoal', textContent: chosen ? 'Bırak' : 'Bu tur',
      ariaLabel: chosen ? `Bu turun hedefi olmaktan çıkar: ${task.text}` : `Bu turun hedefi yap: ${task.text}`,
      on: { click: () => (chosen ? this.#do('goal', { goal: null }) : this.#pick(task)) },
    });
    if (pick) pick.dataset.key = `sec-${task.id}`;
    const remove = el('button', { className: 'icon', ariaLabel: `Sil: ${task.text}`, title: 'Sil',
      on: { click: () => this.#ask('Hedef silinsin mi?', task.text, 'Sil', 'deleteTask', { taskId: task.id }) } }, drawn('sil', 'M6.5 6.5l11 11M17.5 6.5l-11 11'));
    remove.dataset.key = `sil-${task.id}`;
    return el('li', { className: chosen ? 'chosen' : '' },
      el('label', {}, tick, el('span', {}, el('span', { className: 'text', textContent: task.text }), chosen ? el('small', { textContent: 'Bu turun hedefi, grup görüyor' }) : null)), pick || null, remove);
  }

  #adder(placeholder, ariaLabel, maxLength, label, save) {
    const field = el('input', { placeholder, ariaLabel, maxLength, enterKeyHint: 'done' });
    const form = el('form', { className: 'goal', on: { submit: async (e) => {
      e.preventDefault();
      const text = field.value.trim();
      if (!text) return field.focus();
      if (form.busy) return;
      form.busy = true;
      // Yanıt beklenirken yazılan sonraki satır silinmesin.
      const typed = field.value;
      if (await save(text) && field.value === typed) field.value = '';
      form.busy = false;
    } } }, field, el('button', { textContent: label }));
    form.field = field;
    return form;
  }

  // ───── Eylemler ─────

  async #do(action, value, then) {
    this.error.textContent = '';
    this.last.hidden = true;
    const error = await this.run(action, value);
    this.error.textContent = error;
    if (error) this.error.scrollIntoView({ block: 'nearest' });
    else then?.();
    return !error;
  }

  async #tick(task, box) {
    const done = box.checked;
    const saved = await this.#do('tickTask', { taskId: task.id, done });
    if (!saved) { box.checked = !done; return; }
    this.news.textContent = done ? `Bitti: ${task.text}` : `Yeniden listende: ${task.text}`;
    this.undo.hidden = !done;
    this.undo.onclick = async () => {
      const group = this.groups.get(task.lessonId);
      if (await this.#do('tickTask', { taskId: task.id, done: false })) group?.node.querySelector('summary').focus({ preventScroll: true });
    };
    this.last.hidden = false;
  }

  #pick(task) {
    const key = `hedef-gorunur-${this.host.me.id}`;
    const save = () => this.#do('goal', { goal: null, taskId: task.id });
    if (localStorage.getItem(key)) return save();
    this.#show('Hedefin gruba görünecek', [
      el('p', { className: 'what', textContent: task.text }),
      el('p', { textContent: 'Bu satır masanda durur ve gruptaki herkes okur. Ders adın, sürelerin ve listenin kalanı görünmez.' }),
      el('p', { className: 'quiet', textContent: 'Tur sonunda "Bitti" dersen listende de tiklenir. Bunu bir daha sormayacağız.' }),
    ], 'Bu turun hedefi yap', async () => {
      const saved = await save();
      if (saved) localStorage.setItem(key, '1');
      return saved;
    });
  }

  #edit(id) {
    const lesson = this.lessons.items.find((l) => l.id === id);
    if (!lesson) return;
    const name = el('input', { value: lesson.name, maxLength: 60, required: true });
    this.#show('Dersi düzenle', [el('label', { className: 'field' }, el('span', { textContent: 'Dersin adı' }), name)], 'Kaydet',
      () => this.#do('renameLesson', { lessonId: id, name: name.value }),
      el('button', { type: 'button', className: 'danger', textContent: 'Dersi sil', on: { click: () => {
        const count = this.lessons.tasks.filter((t) => t.lessonId === id).length;
        this.#ask('Ders silinsin mi?', `${lesson.name}${count ? `, ${count} hedefi` : ''} ve bu derse yazılan süre silinir, geri gelmez. Puanın ve seviyen değişmez.`, 'Dersi sil', 'deleteLesson', { lessonId: id });
      } } }));
  }

  #ask(title, text, label, action, value) {
    this.#show(title, [el('p', { className: 'what', textContent: text })], label, () => this.#do(action, value), null, 'danger');
  }

  #show(title, body, label, save, extra = null, kind = 'primary') {
    const error = el('p', { className: 'error', role: 'alert' });
    const heading = el('h2', { textContent: title, id: 'ders-baslik' });
    this.dialog.setAttribute('aria-labelledby', heading.id);
    this.dialog.replaceChildren(el('form', { on: { submit: async (e) => {
      e.preventDefault();
      if (await save()) return this.dialog.close();
      // Pencere açıkken arkadaki satır görünmez.
      error.textContent = this.error.textContent;
      this.error.textContent = '';
    } } }, heading, ...body, error, el('div', { className: 'actions' }, extra,
      el('button', { type: 'button', textContent: 'Vazgeç', on: { click: () => this.dialog.close() } }), el('button', { className: kind, textContent: label }))));
    if (this.dialog.open) return;
    this.opener = [document.activeElement, document.activeElement.closest('details.lesson')];
    this.dialog.showModal();
  }
}
