# gdb içinde çalışır: her Skia önbelleğine hangi iş parçacığı dokunuyor?
import gdb, time, collections
say = collections.Counter(); izler = {}
bas = time.time()
class Nokta(gdb.Breakpoint):
    def stop(self):
        t = gdb.selected_thread(); ad = t.name if t.num != 1 else 'ANA'
        kutu = int(gdb.parse_and_eval('$rdi'))
        k = (hex(kutu), ad, self.location.split('::')[-1])
        say[k] += 1
        if say[k] == 1:
            izler[k] = gdb.execute('bt 14', to_string=True)
        return time.time() - bas > 45 or sum(say.values()) > 60000
for ad in ('notifyARefCntReachedZero', 'refAndMakeResourceMRU', 'insertResource', 'findAndRefScratchResource'):
    Nokta('GrResourceCache::' + ad)
gdb.execute('continue')
sahip = collections.defaultdict(set)
for (k, t, f), n in sorted(say.items()):
    print(f'SAYIM onbellek={k} is_parcacigi={t} islev={f} kez={n}'); sahip[k].add(t)
print('ORTAK', {k: sorted(v) for k, v in sahip.items() if len(v) > 1} or 'yok')
for (k, t, f), iz in izler.items():
    if len(sahip[k]) > 1:
        print(f'--- IZ {t} {f}')
        for l in iz.splitlines(): print('  ', l[:150])
gdb.execute('detach')
