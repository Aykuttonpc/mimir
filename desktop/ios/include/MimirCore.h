#ifndef MIMIR_CORE_H
#define MIMIR_CORE_H

#include <stdint.h>

typedef struct MimirCore MimirCore;

/// Kaydı açar ve bağlantı döngüsünü başlatır. Başarıda NULL, hatada mimir_free ile bırakılacak metin döner.
/// `on_update` arka plan iş parçacığından çağrılır; verilen metin çağrı bitince geçersizdir.
char *mimir_open(const char *server, const char *path, const uint8_t key[32],
                 void (*on_update)(const char *json), MimirCore **out);

/// `{"ok": …}` ya da `{"error": {"code": …, "message": …}}` döner; mimir_free ile bırakılır. Ağ beklerken durur.
char *mimir_call(const MimirCore *core, const char *command, const char *args);

void mimir_free(char *text);

#endif
