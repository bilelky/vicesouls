# The launcher's portraits: how each look stands (read by launcher-art.py). look, clip, ms, yaw, pitch, how much of his size
# (ankles to head) the picture covers, how far under its top his head is.
STYLE = {"gojo": "gk_gojo", "sukuna": "gk_sukuna", "goku": "gk_base", "vegeta": "gk_vbase", "jotaro": "gk_jotaro", "dio": "gk_dio", "naruto": "gk_naruto", "hokage": "gk_hokage", "sasuke": "gk_sasuke"}
EXTRA = {"sukuna": ["intro1", "sukuna_idle", "sukuna_idlestance"], "goku": ["gk_dz_goku_idle", "gk_base_ki_stance"], "vegeta": ["gk_vbase_ki_stance"]}
BUST_CLIP, BUST_COVERS, BUST_OVER = {}, {"narutofox": 0.95}, {"narutofox": 0.42, "goku": 0.20, "vegeta": 0.22}
_n = {"gojo": "gojo gojo-yeux gojo-realiste gojo-tshirt gojo-jjk gojo-jjk-yeux",
      "sukuna": "sukuna sukuna-bare sukuna-megumi-black sukuna-megumi-white sukuna-jjk sukuna-jjk-heian",
      "goku": "goku goku-ssj goku-ssj2 goku-ssj3 goku-ssj4 goku-god goku-blue goku-ui goku-mui",
      "vegeta": "vegeta vegeta-ssj vegeta-ssj2 vegeta-god vegeta-blue vegeta-evo vegeta-ego",
      "jotaro": "jotaro jotaro-2 jotaro-3 jotaro-4 jotaro-5 jotaro-6 jotaro-7",
      "dio": "dio dio-2 dio-3 dio-4 dio-5 dio-6 dio-7 dio-8 dio-9",
      "naruto": "naruto narutosage narutokurama narutosix narutofox",
      "hokage": "hokage hokagekurama hokagebaryon",
      "sasuke": "sasuke sasukewings sasukerinnegan sasukeadult sasukesusanoo"}
# Each look's own style, where its form has one (the clips' names).
_s = {"goku": "gk_base", "goku-ssj": "gk_ssj", "goku-ssj2": "gk_ssj2", "goku-ssj3": "gk_ssj3", "goku-ssj4": "gk_ssj4", "goku-god": "gk_god", "goku-blue": "gk_blue", "goku-ui": "gk_ui", "goku-mui": "gk_mui",
      "vegeta": "gk_vbase", "vegeta-ssj": "gk_vssj", "vegeta-ssj2": "gk_vssj2", "vegeta-god": "gk_vgod", "vegeta-blue": "gk_vblue", "vegeta-evo": "gk_vevo", "vegeta-ego": "gk_vego"}
_s.update({x: "gk_" + x for x in (_n["naruto"] + " " + _n["hokage"] + " " + _n["sasuke"]).split()})
# clip, ms, yaw, pitch, covers, over.
_p = {"gojo": ("charge_loop", 1100, -25, -7, 0.82, 0.17), "sukuna": ("win", 500, 25, -7, 0.86, 0.17), "goku": ("guard", 300, 25, -7, 0.92, 0.25), "vegeta": ("taunt", 500, 25, -7, 0.94, 0.30),
      "jotaro": ("win", 0, 25, -8, 0.82, 0.15), "dio": ("win", 1900, 25, -7, 0.80, 0.18), "naruto": ("charge_loop", 0, 25, -6, 0.82, 0.20), "hokage": ("win", 1900, 25, -6, 0.86, 0.18), "sasuke": ("win", 500, 25, -7, 0.86, 0.18)}
# Those whose own clip hides them or leaves the picture.
_own = {"narutokurama": ("guard", 300, 25, -6, 0.90, 0.20), "narutosage": ("guard", 300, 25, -6, 0.88, 0.20), "narutosix": ("guard", 300, 25, -6, 0.90, 0.20), "narutofox": ("guard", 300, 25, -6, 1.75, 0.50),
        "hokagebaryon": ("guard", 300, 25, -6, 1.0, 0.25), "sasukewings": ("guard", 300, 25, -6, 0.95, 0.25), "sasukesusanoo": ("guard", 300, 15, -6, 1.05, 0.30)}
for _w, _l in _n.items():
    LOOKS[_w] = []
    for _x in _l.split():
        _c, *_r = _own.get(_x, _p[_w])
        _k = _s.get(_x, STYLE[_w])
        LOOKS[_w].append((_x, f"{_k}_{_c}", *_r))
        BUST_CLIP[_x] = f"{_k}_guard"
    BUST[_w] = (STYLE[_w] + "_guard", 300, 22)
