# ViceSoulsRuntime: movesets (API 12)

The runtime knows no character. A host gives it movesets as TOML (`vs_load`), then each pass the buttons, the hands, the
aim and the targets (`vs_step`); it answers with commands: play a clip, a projectile leaves, someone is hit, the body is
free again. Time is frames of 1/60 s; the same inputs give the same states.

```toml
schema = 1
start = [{ on = "tap", button = "strike", to = "one" }]   # what begins from a free body, the first that fits
[rules]          # hold_frames, buffer_frames, seek, combo_from, combo_step, combo_floor, behind, pitch_deg
[shot.ball]      # damage, speed (m/s), life (s); turn (degrees/s to its target), push (m/s), radius
[blow.jab]       # damage, reach (m), react = stagger | launch | lift | slam; push, stop_frames, firm_frames (no button gets out of it for so long)
[action.one]
clip = "one"                 # or clips_by_pitch = [level, up, down]
frames = 20
face = "target"              # target | aim | run (where the stick asks) | keep
seek = true                  # takes the nearest body ahead, within [rules] seek
lunge = 12.0                 # runs to it, to arm's length
wait = { at = 3, most = 60 } # stands at this frame while it is out of reach
events = [{ at = 4, do = "strike", blow = ["jab"] }, { at = 8, do = "rest" }]
links = [{ on = "press", button = "strike", to = "two", after = 10, landed = true }]
```

- Events: `fire` (`hand` right, left, both; `shot`), `strike` (a blow opens; each target is hit once), `rest` (it closes).
- Links, in order: `press` (remembered `buffer_frames`), `tap`, `hold`, `held`, `free`, `end`, `after`. Conditions: `dir`
  (up, down, left, right), `after` (frame), `landed`, `until_row`.
- `charge = n`: a whole charge in n frames, carried to the next action; `levels` choose the shot or the blow.
- `loop = true` needs a link that leaves it: a loop nothing ends is refused, as any text that does not read (the one
  loaded before stays).
- Getting about: `run` (m/s along the aim, or where the stick asks), `lunge` (to the target), both from frame `moves_from`;
  before it, `path = [[frame, right, ahead], ...]` in metres from where it began. `seek_far` takes a target from further
  than the rules' `seek`, `cone` (a cosine) only one near the aim. The speed the host is told is the mean of its pass.
- `leaves = n`: from frame n on only the body comes to rest; the stick pushed ends the action there (else it plays to its end).
- `{ at = 5, do = "blink", gap = 1.0 }`: behind its target at once (`VS_COMMAND_BLINK`: the host puts the body there).
- Links `near` (at arm's length, or `within` metres; or no target left), `dry` (no energy), `blocked` (the host did not let it through), and
  the conditions `target`, `grounded` (true or false), `dir = "none"`.
- `row`, `fresh_row`: actions counted for `until_row`.

## Energy (optional)

```toml
[energy]        # without it nothing costs
most = 1000     # start, charge and regen (a second), regen_limit (what comes back by itself stops there)
stocks_most = 6 # stocks_start, stocks_gain (a second)
power_charge_s = 2.0 # recharging while full, with a stock: the powered-up mode after this long, for power_s
```

- Shots: `cost`, paid as they leave; a charged one leaves as the strongest he can pay. Blows: `gain`, given when they hit.
- Actions: `drain` (a second), `cost`, `stocks`, `powered = true` (only in that mode), `needs` (asked, not taken; its first shot's cost unless
  more is said), `recharge = true`.
- What cannot be paid does not begin: `VS_COMMAND_REFUSED`, once, and that button is dead until it is let go.
- Button `charge`: `held` is off and `free` on while powered up. Energy is kept from one moveset to another.
- `VS_ACTOR_TIRELESS`: nothing costs. `vs_spend`: what a technique of the host's own takes, or only asks.
- `VS_ACTOR_STRUCK`: hurt since the last step. What has `recharge` stops, and its button has to be let go before it starts again.

## Guarding, being hurt, the powered-up mode

- Button `fly` (API 9): held by the host for as long as a fast flight asked once lasts.
- `steered = true`: `run` only while the stick is pushed; let go, the actor stays where it is.
- Buttons `guard` and `pose` beside `strike`, `ki`, `volley`, `charge`, `dodge`.
- `guards = true`: while it runs, what hurts its actor does nothing (`VS_COMMAND_UNTOUCHED`: the host gives the life back).
- Link `struck`: hurt since the last step. Its conditions: `within` (metres to whoever did it), `hard` (`VS_ACTOR_HARD`),
  `behind` (true or false), `before` (the action is at most so many frames old: a guard raised in time), `dir`. Whoever
  struck becomes the target. Link `risen`: the body is its own again after a fall (`VS_ACTOR_RISEN`).
- Link `turn`: the stick asks for the other way, `angle` degrees off or more. `turns`: how fast `face = "run"` comes round.
- A blow's `yaw`: whom it sends off goes so many degrees to the right. `powered` (blow, shot): its damage times this in the
  powered-up mode. `charge_powered`: the frames of a whole charge there; `powered = "name"` on a `strike`: its blow then.
- `gain` with `weakens = true`: once the powered-up mode is over, what comes back is halved until the energy is whole
  (`VS_COMMAND_WEAK`).
- A link with no button takes nothing asked meanwhile: a blow pressed as one action runs into the next is kept.

## Locking on (optional)

```toml
[lock]
far = 50.0        # metres; cone (a cosine): the nearest to its aim within it
near = 10.0       # else whoever is this near
cone = 0.5
lost_frames = 30  # out of the host's list this long, it is lost
```

- Buttons `lock` (on, then off), `lock_left`, `lock_right` (the next one that way). `VS_COMMAND_LOCK` says who, or nobody.
- Moves, shots and techniques go to the one locked on first.

## Techniques: what its actor has at hand

```toml
technique = [
  { slot = 0, name = "Beam", kind = "special", energy = 300, host = "beam" },        # the host's own, by that name
  { slot = 1, name = "Rush", kind = "special", energy = 300, pays = 150, to = "rush_start", target = 60.0 },
  { slot = 2, name = "Last one", kind = "ultimate", energy = 1000, powered = true }, # shown, nothing does it yet
]
```

- Asked by slot (`vs_step`). `pays` is what it takes as it begins, the rest an action's `cost`. `target`: someone is needed, this
  far at most; without it, the one it aims at is still taken when there is one.
- `vs_techniques` gives a panel each one's name, cost, conditions and why it cannot be done now (`VS_WHY_*`). A press that cannot
  be done gives `VS_COMMAND_REFUSED` with the same reasons.
- `commits = true` on an action: no technique takes its place while it runs.

## Scenes of two

`scene = [[frame, right, ahead, up, right, ahead, up], ...]` on an action: where the actor, then its target, are by frame, in metres,
from a place that puts the target where it stands as the scene begins.

- Scenes that follow one another keep their heading. `origin` says where the next one stands: `"target"` (by default) where the
  last one left the target; `"same"`, the place of the last one, both going on in it; `"ground"`, as `"target"` but its height
  nought is someone standing on the ground (`VsActorIn.floor`). Neither goes under the ground.
- Further than 1.5 m in a step is a cut, not a move: `VS_COMMAND_CARRY` has `extra` 1, the target is there at once.
- `VS_COMMAND_SCENE`: one begins; its middle and its ahead, for what the host shows with it.
- `VS_COMMAND_CARRY` gives the target's place, once a pass. The target gone, the scene is over.
- `{ do = "hit", blow = "jab" }` lands for sure; a blow that does not stagger lets the target go.
- `{ do = "leave" }`, `{ do = "come" }`: it stays where it is, then is at its place at once (`VS_COMMAND_BLINK`).
- `VsActorOut.away`: between `leave` and `come`, for the host to hide it. `VsActorOut.aloft`: its height is the moveset's, on foot too.

## Other events

- `{ do = "cue", cue = "sound cry" }`: a mark for the host, by its name (`VS_COMMAND_CUE`, `vs_name` kind 4).
- `burst` (`blow`, `radius`): whoever is this near takes it. `boost` (`blows`, `shots`, `seconds`): worth so much more for a time.
- `stop` (`seconds`, API 10): time stands still for every other actor for so long (`VS_COMMAND_STOP`, `stopped`, `stop_s`):
  what they do, their shots and their pilots stay as they are. What its owner does to them meanwhile is shown at once
  (`VS_HIT_KEPT`) and taken all together when time goes on: one hit, the sum of the points, the heaviest way of taking it;
  neither a guard nor a `sense` of before helps then. It ends with its time, or at once when its owner is out, held, taken
  over by the host (`VS_ACTOR_BROKEN`) or gone. A shot with `hangs` (metres) stays that far before whoever it would reach
  until then (thrown knives).
- A blow with `other = true` (API 10) leaves from its actor's other body (`VsActorIn.other`, a Stand), where it has one.
  What strikes that body strikes the actor, once. `arm` (metres, on an action): where `lunge` stops, instead of an arm's
  length: that of a Stand that goes ahead of its user. One that goes round (`loop`) with a `lunge` keeps after its target, blow
  after blow, as they push it away.
- `gain` (`energy`, `stocks`, `power = true`): given at once. `sense` (`seconds`, `to`): the next thing that hurts it does not
  (`VS_COMMAND_UNTOUCHED`), and it answers by that action.
- `fire` takes `yaw` and `pitch`: its way turned from the aim; `rise`: from so many metres over the hands, coming down.
  A shot's `blast` (a blow) and `blast_radius`: where it ends on something, whoever is near takes it.
- Links `met` (a shot of its own reaches someone: what follows, a scene say, takes the place of its blow) and `spent` (none of its
  shots flies any more). Without a `met` link in what it does, the shot hits as any other.
- `face = "foe"`: its target, the aim when there is none.

## Two actors against each other

An actor with a `body` is a target too: the others' blows on it are answered by its own moveset, its life (`life`) goes down, and
at nothing it is out. The host only shows what it is told.

- `[rules] guarded`: the share of a blow a guard lets through. `crush`: the push from which a blow is `hard` and opens a guard.
- Links of `start` for what is done to it: `struck` with `react = "stagger" | "launch" | "lift" | "slam"`, `out` (its life is
  over), `loose` (let go by a scene without a blow that sends it off), `broken` (it got out of a hold).
- `flung = true`: the body goes as the blow sent it; `falls` (m/s, each second), `slows` (share of its pace lost a second).
  Links `ground` and `wall`: `faster` (m/s at least), `keep` (the share of the pace kept). `down = true`: it lies, and stays
  so once out. `untouched = [from, to]`: nothing touches it during these frames.
- `victim = "clip"` beside a `scene`: what the one held plays, a clip of the holder's moveset (`VS_COMMAND_PLAY` has its `set`).
- `looks = [[frame, degrees], ...]` on a scene: which way the one held looks from that frame on, to the right of the scene's own
  way (from who plays it to them); 180: at who plays it. Without it, along the scene's way: their movement turns them itself.
- `breaks = n` on a scene: during its first n frames the one held gets out by pressing strike; both go by their `broken` link,
  the holder's from the action, the other's from `start`.
- A shot's `react`; `to` and `host` together on a technique: the host's own beam for a player, the action for a pilot.
- A wound the host did itself (`wound`, `wound_by`, `wound_react`, `wound_push`, `wound_way`) is answered as a blow.
- `VS_HIT_GUARDED`, `VS_HIT_EVADED`, `VS_HIT_ACTOR` on `VS_COMMAND_HIT`: how it was taken, and that the runtime answers it.

### Trading blows (optional)

```toml
[trade]
first = "trade_a"  # what each of the two plays meanwhile: loops that commit
other = "trade_b"
win = "trade_win"  # the one who wins: its blow reaches the other for sure
lose = "trade_lose" # flung: how the other goes off
apart = 1.0        # metres between them
within = 10        # frames apart their two blows may be
pace = 0.07        # what one push a second more than the other's is worth (shares a second)
lasts = 150        # frames after which it weighs more and more; again: frames before another
```

- `trades = true` on an action: its blow, met by another such one of an actor that faces it, hurts nobody and begins the exchange.
- Pushes: strike, ki, volley and dodge pressed again and again, or a quarter turn of the stick. A pilot pushes by its level.
- `VS_COMMAND_TRADE` once a step: the share, then won, lost or given up. Nobody else's blow touches either of them meanwhile.

## The STORM family: on foot, in combos, with helpers (since API 11, all optional)

Nothing here is a mode: a moveset uses what it needs. `tests/arena.toml` is two fighters of our own that use each once.

```toml
[energy]
name = "CHAKRA"              # the words a host's gauges say (`vs_name` kind 5: 0 this, 1 `stocks_name`, 2 `spares_name`)
spares_name = "SUBSTITUTION"
spares_most = 4              # spare stocks, apart from the energy and its stocks; spares_start (all of them), spares_gain (a second)
[guard]                      # a guard that wears out
most = 300                   # a guarded blow takes its whole damage from it
regen = 100                  # a second, once nothing has struck it for `after_s`
after_s = 1.0
```

- `spares = 1` on an action: what it takes of them. None left: `VS_WHY_SPARES`. A substitution is a link `press` of the action
  of being hurt, to one with `spares`, `untouched` and a `blink`.
- The guard worn to nothing: link `struck` with `hard = true`, `VS_HIT_CRUSHED` on the hit, and it is whole again after that.
- `under = 0.4` on a link or a technique: only with that share of its life left or less (`VS_WHY_LIFE`). The host's own life says
  nothing: then it always can.
- `leap = [up, out]` (m/s; `out` where the stick asks) on an action: it leaves the ground. `air = true`: it goes on as it was in
  the air. Both fall by `falls` (and `slows`) and take the links `ground` and `wall`; not with `flung`, which is the other's doing.
- `{ at = 59, do = "form", form = "name" }`: it becomes another form (`VS_COMMAND_FORM`, kind 6), whose moveset the host gives it.
  Each form's techniques say which others it can reach and at what price: a graph, not a ladder.

### Helpers: doubles, summons

```toml
[helper.double]
comes = "appears"            # clip, comes_frames; the same for does / does_frames (asked for) and goes / goes_frames
comes_frames = 12
runs = "runs"                # it goes to the target at `pace` m/s, to `arm` metres of it; without `runs` it stays where it came
does = "one"
does_frames = 20
blows = [{ at = 8, blow = "double" }]  # in `does`; `around = 4.0`: all who are this near, not only its target
rounds = 2                   # how often it does it
life = 1                     # 0: nothing touches it; else it is a target (`VS_TARGET_HELPER`) and a blow can undo it
lasts = 6.0                  # seconds at most
most = 4                     # of this kind for one actor; never more in all than its host can show (`VsActorIn.shows`)
```

- `{ at = 12, do = "call", helper = "double", right = 1.2, ahead = 0 }` on an action. `VS_COMMAND_CALL`, then each step
  `VsOutput.helpers` says where each one is and what it plays; `VS_COMMAND_GONE` (`extra` 1: undone by a blow).
- **Nobody strikes unseen.** The host says in `VsActorIn.shows` how many it can draw for this actor (0: none, and nothing is
  called). One more, and the one there the longest goes. Those on their way out (`goes`) strike nobody and nothing strikes them:
  a host short of room leaves them out first.
- Its blows are its caller's: same combo, same hit. Nobody locks on to it. While time is stopped for its caller it stays as it is.

### What lasts on somebody, changing places, a great body, walls (API 12)

`tests/marks.toml` is one fighter of our own that uses each once.

```toml
[mark.fire]                  # what a blow or a shot leaves on whom it lands on: `mark = "fire"` on it
lasts = 4.0                  # seconds; the same again on the same one begins again, never twice at once
damage = 20                  # each `every` seconds (0.5): `VS_REACT_NONE`, it goes on with what it does, its guard says nothing
ends = ["recharge"]          # before its time: "hit" (a blow lands on it), "dodge", "recharge", "owner" (who left it is hurt or out)
[mark.stare]
lasts = 3.0
holds = true                 # it does nothing meanwhile, it alone: no one else's time is stopped
clip = "stands"              # what it plays then (a clip of who left it)
struggle = 0.1               # each press of its own takes so much off
through = false              # true: left through a guard too
```

- `VS_COMMAND_MARK` says when it begins (`amount`: for how long) and when it is over (0), `vs_name` kind 8 its name.
  `VsActorOut.bound`, `bound_s`: what holds an actor. A body of the host's is held by `VS_REACT_BIND` and the blow's `push`.
- A mark is over too when its target is out, made whole again, or not shown for 40 steps. Time stopped, it waits.
- `{ at = 10, do = "swap" }`: it and its target each stand where the other stood, looking at each other: `VS_COMMAND_BLINK` for
  it, `VS_COMMAND_PUT` for the other, whose action is broken off. Not with one a scene holds, one that is out, one nothing
  moves: then nobody goes anywhere (a blink with no target). With `helper = "double"`: with the first of its doubles.

```toml
[helper.guardian]            # a great body round its actor
follows = [0, -0.5, 1.5]     # to its right, ahead, up: it goes where it goes, `does` again and again until `lasts`
radius = 1.2
half = 2.0                   # half its height over its width: blows and shots meet it at any of it
shelters = 0.8               # of a blow meant for its actor, it takes this much (off its `life`), the actor the rest, unmoved
orders = [{ name = "sweep", clip = "sweep", frames = 40, blows = [{ at = 20, blow = "sweep" }] }]
```

- `{ do = "order", helper = "guardian", order = "sweep" }`: it does that once. `tall = 4.0` on a blow: how far over and under it
  reaches (1.6).
- `{ do = "call", helper = "greater", instead = "guardian" }`: what it becomes: the one is gone, the other is there in its place.
- `clings = 7.0` on an action: it runs on the wall before it as the stick says (up, down, along it). The host says the wall
  (`VsActorIn.wall`, the way out of it). Links `walled` (with a button: while it is down) and `unwalled`.

`pilot`: who presses the buttons. 0 the host, then the runtime's own: stands still, guards, strikes only, fights. `level`: 0 to 1.
A pilot presses buttons and asks techniques by slot, nothing more: same costs, same frames, same refusals. Same inputs, same fight.

Flags: `VS_ACTOR_WHOLE` (made whole again), `VS_ACTOR_ENDLESS` (its life never goes down), `VS_ACTOR_FEARLESS` (nothing holds it),
`VS_ACTOR_PAUSED` (what it does and its shots stay as they are, nothing asked of it is kept: two beams that push each other).

The C header is `crates/vicesouls-runtime/include/vicesouls_runtime.h`; its sizes are checked by `tests/abi.rs`.
