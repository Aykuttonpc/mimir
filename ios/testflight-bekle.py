"""Verilen sürüm TestFlight'ta bütün testçilere açılana kadar bekler.
   testflight-bekle.py <bundle id> <sürüm>
"""
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

import jwt

API = "https://api.appstoreconnect.apple.com/v1/"
WAIT_SECONDS = 5 * 3600
OPEN = "IN_BETA_TESTING"
BROKEN = {"PROCESSING_EXCEPTION", "EXPIRED", "BETA_REJECTED"}


def get(path, **query):
    now = int(time.time())
    token = jwt.encode(
        {"iss": os.environ["ASC_ISSUER_ID"], "iat": now, "exp": now + 600, "aud": "appstoreconnect-v1"},
        os.environ["ASC_KEY_P8"], algorithm="ES256", headers={"kid": os.environ["ASC_KEY_ID"]})
    url = API + path + "?" + urllib.parse.urlencode(query)
    request = urllib.request.Request(url, headers={"Authorization": "Bearer " + token})
    with urllib.request.urlopen(request, timeout=30) as reply:
        return json.load(reply)


def state(app, version):
    """(iç testçiler, dış testçiler) için yapının durumu; yapı daha görünmüyorsa None."""
    reply = get("builds", **{"filter[app]": app, "filter[preReleaseVersion.version]": version,
                             "include": "buildBetaDetail", "limit": 1, "sort": "-uploadedDate"})
    details = [i["attributes"] for i in reply.get("included", []) if i["type"] == "buildBetaDetails"]
    return (details[0]["internalBuildState"], details[0]["externalBuildState"]) if details else None


def ready(states, external):
    return states is not None and states[0] == OPEN and (not external or states[1] == OPEN)


def main(bundle, version):
    app = next(a["id"] for a in get("apps", **{"filter[bundleId]": bundle})["data"]
               if a["attributes"]["bundleId"] == bundle)
    groups = get("betaGroups", **{"filter[app]": app, "limit": 200})["data"]
    # Dış testçi varsa onlar da kurabilmeli, yoksa zorunlu güncelleme onları dışarıda bırakır.
    external = any(not g["attributes"]["isInternalGroup"] for g in groups)
    end, last = time.time() + WAIT_SECONDS, "başlangıç"
    while time.time() < end:
        try:
            states = state(app, version)
        except (urllib.error.URLError, TimeoutError) as error:
            if getattr(error, "code", 500) in (401, 403):
                raise
            states = last
        if states != last:
            print(time.strftime("%H:%M"), "durum:", states, flush=True)
            if states and "MISSING_EXPORT_COMPLIANCE" in states:
                print("::warning::App Store Connect'te şifreleme sorusu yanıt bekliyor.", flush=True)
            last = states
        if ready(states, external):
            return 0
        if states and BROKEN & set(states):
            print("::error::Yapı kullanılamıyor:", states)
            return 1
        time.sleep(60)
    print("::error::Yapı testçilere açılmadı; eski sürümler açık bırakıldı.")
    return 1


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
