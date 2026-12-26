/* ViceSoulsRuntime.dll: C ABI (64-bit). The same as src/abi.rs; checked by tests/abi.rs.
 *
 * What the host passes is read during the call only. What the runtime gives back is its own, readable until the next
 * vs_step or vs_destroy of that instance. Nothing is freed across. One call at a time on an instance. */
#ifndef VICESOULS_RUNTIME_H
#define VICESOULS_RUNTIME_H
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif

#define VS_API_VERSION 12u

#define VS_OK 0
#define VS_BAD_ARGUMENT (-1)
#define VS_BAD_SIZE (-2)
#define VS_BAD_VERSION (-3)
#define VS_PANIC (-4) /* the instance is dead from now on */
#define VS_DEAD (-5)  /* only vs_destroy still acts */
#define VS_BAD_DATA (-6) /* a moveset does not read: why is in the log */
#define VS_NOT_ENOUGH (-7) /* vs_spend: the actor has not that much; nothing was taken */

/* What these do is the moveset's (docs/MOVESET.md). */
#define VS_BUTTON_STRIKE 1u
#define VS_BUTTON_KI 2u
#define VS_BUTTON_VOLLEY 4u
#define VS_BUTTON_CHARGE 8u
#define VS_BUTTON_DODGE 16u
/* Pressed, not linked to actions: lock on (or let go), the next one to the left, to the right. */
#define VS_BUTTON_LOCK 32u
#define VS_BUTTON_LOCK_LEFT 64u
#define VS_BUTTON_LOCK_RIGHT 128u
/* Linked to actions as the first five. */
#define VS_BUTTON_GUARD 256u
#define VS_BUTTON_POSE 512u
#define VS_BUTTON_FLY 1024u
#define VS_ACTOR_BROKEN 1u /* what it does is taken from it */
#define VS_ACTOR_GROUNDED 2u /* on foot: it runs level */
#define VS_ACTOR_TIRELESS 4u /* nothing costs it anything */
#define VS_ACTOR_STRUCK 8u /* it was hurt since the last step: its recharge is broken off */
#define VS_ACTOR_HARD 16u /* with VS_ACTOR_STRUCK: a heavy one */
#define VS_ACTOR_RISEN 32u /* it was thrown down, its body is its own again */
#define VS_ACTOR_WHOLE 64u     /* as at the beginning again */
#define VS_ACTOR_ENDLESS 128u  /* its life never goes down */
#define VS_ACTOR_FEARLESS 256u /* nothing hurts it, nothing moves it */
#define VS_ACTOR_PAUSED 512u   /* what it does and its shots stay as they are */
#define VS_TARGET_BODY 1u  /* a living body: blows, homing shots */
#define VS_TARGET_THING 2u /* a vehicle: shots only */
#define VS_TARGET_OTHER 4u /* the runtime's own: an actor's other body, under the same number */
#define VS_TARGET_HELPER 8u /* the runtime's own: a helper that can be struck; nobody locks on to it */
#define VS_HELPER_BODY (1ull << 63) /* the helpers' bodies have their numbers from here up: a host's own are under it */

#define VS_COMMAND_PLAY 1u  /* value: the clip (vs_name); amount: its fade, seconds; at[0]: 1 looped */
#define VS_COMMAND_FIRE 2u  /* value: the projectile; extra: its shot; at, way; amount: hand, 0 right, 1 left, 2 both */
#define VS_COMMAND_SPENT 3u /* value: the projectile; at; amount 1: on what the host said, 0: its time was over */
#define VS_COMMAND_HIT 4u   /* target; value: the projectile, 0 a blow; amount: damage; at, way; push m/s; extra: VS_REACT_* */
#define VS_COMMAND_OVER 5u  /* the actor is free again */
#define VS_COMMAND_REFUSED 6u /* not done; extra: VS_WHY_*; value: the button, or target: the technique's slot + 1; amount, push: energy, stocks needed */
#define VS_COMMAND_POWER 7u /* amount 1: its powered-up mode begins, 0: it is over */
#define VS_COMMAND_BLINK 8u /* it is at `at` at once, facing `way`; target: who it went to */
#define VS_COMMAND_TECHNIQUE 9u /* the host does the technique of slot `value` (vs_name kind 3) and pays it (vs_spend); target: for whom */
#define VS_COMMAND_LOCK 10u /* target: who it is locked on to now (0: nobody); extra 1: the one it had is lost */
#define VS_COMMAND_CARRY 12u /* a scene holds `target`: its place now is `at`, looking `way`; once a vs_step; extra 1: at once, not from where it was */
#define VS_COMMAND_CUE 13u /* a mark of what it does comes; value: its name (vs_name kind 4); at */
#define VS_COMMAND_SCENE 14u /* a scene begins: its middle is `at`, its ahead `way` */
#define VS_COMMAND_WEAK 15u /* amount 1: it is weakened until its energy is whole, 0: no more */
#define VS_COMMAND_TRADE 16u /* an exchange of blows goes on, once a step; target: with whom; amount: its share (0 to 1); extra 1: won, 2: lost, 3: given up */
#define VS_COMMAND_STOP 17u /* amount 1: time stands still for all but this actor, for `push` seconds; 0: it goes on */
#define VS_COMMAND_CALL 18u /* a helper comes; value: its number; extra: what it is (vs_name kind 7); at, way */
#define VS_COMMAND_GONE 19u /* a helper is gone; value: its number; at; extra 1: it was struck */
#define VS_COMMAND_FORM 20u /* it becomes another form; value: its name (vs_name kind 6): the host gives it that moveset */
#define VS_COMMAND_PUT 21u  /* target is at `at` at once, looking `way`, held by nobody: it changed places with this actor */
#define VS_COMMAND_MARK 22u /* what a blow leaves on target; value: what (vs_name kind 8); amount: for how many seconds, 0: over; extra 1: it holds it */
#define VS_COMMAND_UNTOUCHED 11u /* what hurt it since the last step did not: the host gives back what it lost */

#define VS_WHY_ENERGY 1u
#define VS_WHY_STOCKS 2u
#define VS_WHY_POWER 4u   /* only in the powered-up mode */
#define VS_WHY_TARGET 8u  /* nobody to do it to */
#define VS_WHY_FAR 16u
#define VS_WHY_BUSY 32u
#define VS_WHY_MISSING 64u
#define VS_WHY_BLOCKED 128u
#define VS_WHY_SPARES 256u /* no spare stock left */
#define VS_WHY_LIFE 512u   /* too much life left for it */

#define VS_SPEND_ASK 1u     /* only asks whether it could */
#define VS_SPEND_POWERED 2u /* refused out of its powered-up mode */
#define VS_SPEND_GIVE 4u    /* gives instead */

#define VS_PILOT_HOST 0u   /* the host's buttons */
#define VS_PILOT_STILL 1u  /* presses nothing */
#define VS_PILOT_GUARD 2u
#define VS_PILOT_ATTACK 3u /* strikes, never guards */
#define VS_PILOT_FIGHT 4u

#define VS_HIT_ACTOR 1u   /* an actor's body: the runtime has done it all, the host only shows it */
#define VS_HIT_GUARDED 2u
#define VS_HIT_EVADED 4u
#define VS_HIT_OUT 8u     /* its life is over with this one */
#define VS_HIT_KEPT 16u   /* time stands still for it: shown, nothing taken yet; one hit for all of them when time goes on */

#define VS_HIT_CRUSHED 32u /* with VS_HIT_GUARDED: its guard had no strength left, it opens */

#define VS_REACT_STAGGER 0u
#define VS_REACT_LAUNCH 1u
#define VS_REACT_LIFT 2u
#define VS_REACT_SLAM 3u
#define VS_REACT_BIND 4u /* held where it is: `push` is for how long then, in seconds */
#define VS_REACT_NONE 5u /* it goes on with what it does: its life alone is taken */

typedef void (*VsLog)(void* user, int32_t level, const uint8_t* text, size_t len);

typedef struct { uint32_t size, api_version, input_size, output_size; VsLog log; void* log_user; } VsCreate;
typedef struct { uint32_t id, set, flags, held, pressed; float at[3], facing[3], aim[3], hands[2][3], stick[2]; uint32_t ask;
                 uint64_t body; /* its own among the targets (0: none): what others do to it is answered by the runtime */
                 float life; /* when whole (0: the host's) */ float floor; /* its middle's height on the ground under it */
                 uint32_t pilot; float level; /* VS_PILOT_*, 0 to 1 */
                 /* what the host's own doing did to it since the last step: points, by which actor (0: none), VS_REACT_*, m/s, its way */
                 float wound; uint32_t wound_by, wound_react; float wound_push; float wound_way[3];
                 float other_radius; float other[3]; /* another body of its own (a Stand), 0: none */
                 uint32_t shows; /* how many of the bodies it calls the host can show: it never has more */
                 float wall[3]; /* the way out of the wall right before it, 0: none */ float other_half; } VsActorIn;
typedef struct { uint64_t id; uint32_t flags; float radius; float at[3], facing[3]; float half; /* upright: so much over and under at */ uint32_t reserved; } VsTarget;
typedef struct { uint32_t projectile; float at[3]; } VsContact;
typedef struct { uint32_t size, actor_count; const VsActorIn* actors; uint32_t contact_count; const VsContact* contacts;
                 uint32_t target_count; const VsTarget* targets; } VsInput;
typedef struct { uint32_t kind, actor, value, extra; uint64_t target; float amount, push; float at[3], way[3];
                 uint32_t set; /* the moveset value and extra number names of */ uint32_t flags; /* VS_HIT_* */ } VsCommand;
typedef struct { uint32_t id, actor; float at[3], way[3]; float radius, age; } VsProjectile;
typedef struct { uint32_t id, busy; float clip_s, charge; float velocity[3], facing[3]; uint64_t target;
                 float energy, energy_most, stocks, stocks_most, power; uint32_t powered, recharging, action; uint64_t locked; float power_s; uint32_t combo;
                 float boost[2], boost_s, sense_s; /* blows and shots multiplied by, how long still; how long it still evades */
                 uint32_t aloft, away; /* aloft 1: a scene holds its height too, its feet are not put on the ground; away 1: the scene has it out of sight */
                 float life, life_most; uint32_t out, thrown; /* thrown 1: sent off, 2: in another's scene, 3: down */ float dealt; uint32_t pressed;
                 uint32_t stopped; float stop_s; /* time stands still, 1: by it, 2: for it; for how long still */
                 uint32_t bound; float bound_s; /* held by what another left on it */ uint32_t walled; /* on the wall before it */
                 float guard, guard_most; /* the strength its guard has left, of how much (0: none) */
                 float spares, spares_most; /* its spare stocks, apart from the others */ } VsActorOut;
typedef struct { uint32_t id, actor, set, what, clip; float clip_s; float at[3], facing[3]; uint32_t leaves; } VsHelper; /* leaves 1: on its way out, it strikes nobody; vs_name kinds 7 and 0, in `set` */
typedef struct { uint32_t slot, why; float energy, stocks; uint32_t powered, target, running; uint8_t name[48], kind[16]; } VsTechnique;
typedef struct {
    uint32_t size; uint64_t tick, state_hash;
    uint32_t actor_count; const VsActorOut* actors;
    uint32_t command_count; const VsCommand* commands;
    uint32_t projectile_count; const VsProjectile* projectiles;
    uint32_t helper_count; const VsHelper* helpers;
} VsOutput;
typedef struct { uint32_t size; uint64_t steps; float mean_us, most_us; } VsPerf;

#ifdef __cplusplus
#define VS_SIZE(type, bytes) static_assert(sizeof(type) == bytes, #type)
#else
#define VS_SIZE(type, bytes) _Static_assert(sizeof(type) == bytes, #type)
#endif
VS_SIZE(VsCreate, 32);
VS_SIZE(VsActorIn, 184);
VS_SIZE(VsContact, 16);
VS_SIZE(VsTarget, 48);
VS_SIZE(VsInput, 48);
VS_SIZE(VsCommand, 64);
VS_SIZE(VsProjectile, 40);
VS_SIZE(VsActorOut, 184);
VS_SIZE(VsHelper, 52);
VS_SIZE(VsTechnique, 92);
VS_SIZE(VsOutput, 88);
VS_SIZE(VsPerf, 24);

uint32_t vs_api_version(void);
int32_t vs_create(const VsCreate* create, void** instance);
int32_t vs_load(void* instance, uint32_t set, const uint8_t* text, size_t len); /* a moveset, UTF-8 */
int32_t vs_name(void* instance, uint32_t set, uint32_t kind, uint32_t index, const uint8_t** text, size_t* len); /* kind 0 clip, 1 shot, 2 action, 3 what the host does for a slot */
int32_t vs_step(void* instance, uint64_t dt_ns, const VsInput* input, const VsOutput** output);
/* Both taken at once from an actor for what the host does itself: VS_OK, or VS_NOT_ENOUGH and nothing taken. */
int32_t vs_spend(void* instance, uint32_t actor, float energy, float stocks, uint32_t how);
/* The techniques of an actor as they stand now, at most `most` copied; how many there are, or an error. */
int32_t vs_techniques(void* instance, uint32_t actor, VsTechnique* out, uint32_t most);
int32_t vs_perf(void* instance, VsPerf* perf);
int32_t vs_destroy(void* instance);

#ifdef __cplusplus
}
#endif
#endif
