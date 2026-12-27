/* Mathless Gate-D host - a real C program that loads a module `mlc` produced and calls it.
 *
 * This is acceptance D (docs/phase1/SPEC.md section 3-D): the same `.dll` the Rust oracle loads,
 * loaded instead by a C11 host built with MSVC `cl`, over the plain C ABI.
 *
 * What it proves, and how:
 *   - The GENERATED headers are valid C11 and their declarations are correct: each function
 *     pointer type below is checked against the header's own declaration with `_Static_assert`
 *     + `_Generic`, so if a generated signature ever changes shape this file stops compiling.
 *     (The check is unevaluated, so it needs no import library.) The error constant comes
 *     from the header too (`ML_SAFE_DIV_ERR_DIV_BY_ZERO`), not from a number retyped here.
 *   - The module is resolved the way D18 / HOST_ABI describe a host does it: open the file,
 *     look exports up BY NAME, call. No import library, no link-time binding - the host is
 *     never rebuilt when the module is replaced.
 *
 *   - A host REFUSES a module it was not built for. Every module below passes a load-time
 *     gate (abi version + interface fingerprint) before a single call, and with a third
 *     argument the host is handed a deliberately drifted module and must turn it away.
 *
 * What it does NOT prove: anything about Delphi. That arm has its own gate
 * (MATHLESS_GATE_DELPHI), which passes -- but only where a Delphi is installed, never
 * here in CI.
 *
 * usage: host <artifact_dir> <expected_abi_version> [drifted_module.dll] [longest_named.dll]
 *             [renumbered_order.dll]
 */
/* <math.h> is here for the rounding checks: DP-R3 says the module's floor/ceil/round/trunc
   match C's exactly, so the honest test is to call both and compare - including signbit(),
   because the sign of zero is invisible to ==. */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>

/* The compiler's bound on a module name (compiler/src/abi.rs `ML_MAX_MODULE_NAME`), copied
   here because C cannot read it and this host has to size a buffer from it.
   `doc_claims.rs::the_c_host_can_gate_every_module_name_the_compiler_accepts` reads BOTH and
   fails if this one falls behind - the copy is checked, not trusted.

   Why a bound exists at all: since SPEC-qualified-iface-hash the fingerprint export is
   `ml_iface_hash_<module>`, so a DYNAMIC host builds that symbol name from the module it is
   loading. That needs a buffer, and a buffer has an edge. This file used to pick `80`
   independently; an audit measured what that meant - 65 characters gated, 66 refused, while
   `mlc build` accepted 70 and exited 0. The compiler now sets the bound and this follows it,
   because the other direction would make one host's buffer into the language's contract. */
#define ML_MAX_MODULE_NAME 64

#include "discount.h"
#include "safe_div.h"
#include "sum_to.h"
#include "negate_if.h"
#include "count_bounded.h"
#include "discount4.h"
#include "line_total.h"
#include "commission.h"
#include "deduction.h"
#include "pack.h"
#include "vat.h"
#include "carrier.h"
#include "account.h"
#include "claim.h"
#include "money.h"
#include "quote.h"
#include "receipt.h"
#include "cart.h"
#include "parcel.h"
#include "voucher.h"
#include "basket.h"
#include "schedule.h"
#include "allocate.h"
#include "picking.h"
#include "parking.h"
#include "settlement.h"
#include "route.h"
#include "vans.h"
#include "order.h"
/* Included for the header alone (N1): these are exercised by the Rust oracle, but
 * until now no C compiler had read the headers that ship beside them. `shapes.h` is the
 * one that matters most -- shapes.mls collects the export shapes where a mis-written
 * adapter compiles and returns a plausible wrong value. doc_claims.rs fails if a new
 * example appears without a line here. */
#include "add.h"
#include "discount2.h"
#include "discount3.h"
#include "shapes.h"
#include "refund.h"

typedef uint32_t (*abi_version_fn)(void);
typedef uint64_t (*iface_hash_fn)(void);
/* export const (SPEC-constants): a named integer is a VALUE the header carries, so its C
 * spelling is measured here rather than read. `_Generic` sees the expression's TYPE. A
 * negative written bare would still compile, and i32::MIN written `-2147483648` would too -
 * but that is the negation of a literal too big for `int`, so it is not an int, and the
 * "minimum" would not compare as one. shapes.mls declares both on purpose. */
_Static_assert(_Generic(ML_SHAPES_CONST_SHAPE_NEG, int: 1, default: 0),
               "ML_SHAPES_CONST_SHAPE_NEG is not an int");
_Static_assert(ML_SHAPES_CONST_SHAPE_NEG == -1, "ML_SHAPES_CONST_SHAPE_NEG is not -1");
_Static_assert(_Generic(ML_SHAPES_CONST_SHAPE_MIN, int: 1, default: 0),
               "ML_SHAPES_CONST_SHAPE_MIN is not an int");
_Static_assert(ML_SHAPES_CONST_SHAPE_MIN == INT32_MIN, "ML_SHAPES_CONST_SHAPE_MIN is not INT32_MIN");
/* order.mls: the state machine whose codes this host takes from the header, not by hand. */
typedef int32_t (*next_state_fn)(int32_t, int32_t, int32_t *);
_Static_assert(_Generic(&mlx_next_state, next_state_fn: 1, default: 0),
               "generated mlx_next_state signature changed");
/* schedule.mls / allocate.mls: array RETURN (SPEC-array-return). The Q12 triple comes LAST,
 * and here ml_cap and ml_needed count ELEMENTS -- the header says so, and this host allocates
 * with the multiplication on purpose so the trap is written in code and not only in prose. */
typedef int32_t (*schedule_fn)(int32_t, int32_t, int32_t *, int32_t, int32_t *);
typedef int32_t (*one_payment_fn)(int32_t, int32_t, int32_t, int32_t *);
_Static_assert(_Generic(&mlx_one_payment, one_payment_fn: 1, default: 0),
               "generated mlx_one_payment signature changed");
typedef int32_t (*allocate_fn)(const int32_t *, int32_t, int32_t, int32_t *, int32_t,
                               int32_t *);
typedef int32_t (*in_stock_fn)(const int32_t *, int32_t, bool *, int32_t, int32_t *);
/* picking.mls: the lists it works with and the functions that return them do not reach this
   file (SPEC-module-lists). A host sees an array return like the two above. */
typedef int32_t (*picked_fn)(const int32_t *, int32_t, const int32_t *, int32_t, const int32_t *,
                             int32_t, const int32_t *, int32_t, bool *, int32_t, int32_t *);
typedef int32_t (*stock_left_fn)(const int32_t *, int32_t, const int32_t *, int32_t,
                                 const int32_t *, int32_t, const int32_t *, int32_t, int32_t *,
                                 int32_t, int32_t *);
_Static_assert(_Generic(&mlx_picked, picked_fn: 1, default: 0),
               "generated mlx_picked signature changed");
_Static_assert(_Generic(&mlx_stock_left, stock_left_fn: 1, default: 0),
               "generated mlx_stock_left signature changed");

/* basket.mls: array INPUT. One surface parameter is TWO C parameters -- the pointer and the
 * length the compiler appends -- so a host that forgets the second one does not compile,
 * which is the point of writing these typedefs from the header's own declarations. */
typedef int32_t (*basket_total_fn)(const int32_t *, int32_t, const int32_t *, int32_t, int32_t,
                                   int32_t *);
typedef int32_t (*pick_fn)(const int32_t *, int32_t, int32_t, int32_t *);
typedef int32_t (*largest_fn)(const double *, int32_t, double, double *);
typedef int32_t (*how_many_fn)(const bool *, int32_t);
typedef int32_t (*any_set_fn)(const bool *, int32_t, bool *);
typedef double (*discount_fn)(double, bool);
typedef int32_t (*safe_div_fn)(double, double, double *);
typedef int32_t (*sum_to_fn)(int32_t);
typedef int32_t (*negate_if_fn)(int32_t, bool);
typedef int32_t (*count_bounded_fn)(int32_t, int32_t);
typedef double (*discount4_fn)(double, bool);
typedef double (*line_total_fn)(double, int32_t);
typedef int32_t (*boxes_fn)(int32_t, int32_t);
typedef int32_t (*boxes_checked_fn)(int32_t, int32_t, int32_t *);
typedef double (*commission_fn)(double, int32_t *);
typedef double (*unary_f64_fn)(double);
typedef int32_t (*commission_checked_fn)(double, int32_t *, double *);
typedef double (*vat_rate_fn)(const char *);
typedef int32_t (*issuer_of_fn)(const char *);
typedef bool (*is_export_item_fn)(const char *);
typedef int32_t (*carrier_name_fn)(const char *, char *, int32_t, int32_t *);
typedef int32_t (*carrier_label_fn)(const char *, int32_t *, char *, int32_t, int32_t *);
/* The string-slice slice does not change the C ABI either: a span is returned through the
   same Q12 triple a literal is. Same shape as carrier_name, declared separately so that a
   change to one is not silently accepted by the other's typedef. */
typedef int32_t (*bank_code_fn)(const char *, char *, int32_t, int32_t *);
/* Comparing a span does not change the C ABI either: it is an ordinary D17 fallible
   predicate, status out of the return and the answer through an out-param. If the span's
   offsets or length had leaked into the boundary, this typedef would stop matching. */
typedef int32_t (*is_bank_fn)(const char *, bool *);
/* A module that returns UTF-8 does not change the C ABI by one byte: the triple is the same
   one an ASCII label uses. What changes is only what `ml_needed` counts up to. */
typedef int32_t (*label_fn)(const char *, char *, int32_t, int32_t *);
/* A formatted number leaves the module through the same Q12 triple as any other string. What
   is new is only where the bytes come from: the module computes them from a double instead of
   copying them out of memory the host owns. The C ABI does not learn that, and this typedef
   is where "does not learn" is checked at compile time. */
typedef int32_t (*fixed_fn)(double, char *, int32_t, int32_t *);
/* i32 and f64 in -> string! (SPEC-grouped-numbers). */
typedef int32_t (*grouped_fn)(int32_t, double, char *, int32_t, int32_t *);
typedef int32_t (*unit_price_fn)(double, int32_t, double *);
typedef int32_t (*line_check_fn)(int32_t, int32_t *, int32_t *);
/* The concat slice does not change the C ABI: a built string is declared exactly like a
   borrowed one was, with the same Q12 buffer triple. These types say so at compile time. */
typedef int32_t (*full_name_fn)(const char *, const char *, char *, int32_t, int32_t *);
typedef int32_t (*receipt_line_fn)(const char *, int32_t, int32_t, char *, int32_t, int32_t *);
typedef int32_t (*int_to_str_fn)(int32_t, char *, int32_t, int32_t *);
/* cart.mls: a rule with several results stays inside the module, so these are the shapes any
   other export has (SPEC-several-results 2.6). */
typedef int32_t (*two_i32_fallible_fn)(int32_t, int32_t, int32_t *);
typedef int32_t (*cart_label_fn)(int32_t, int32_t, char *, int32_t, int32_t *);
typedef int32_t (*cart_parts_fn)(int32_t, int32_t, int32_t *, int32_t *);
/* parcel.mls: the text functions of the module do not reach this file either
   (SPEC-text-functions 2.6); window and receipt have cart_label's shape. */
typedef int32_t (*parcel_notice_fn)(const char *, int32_t, int32_t, int32_t, char *, int32_t,
                                    int32_t *);
/* voucher.mls: the functions that only check do not reach this file (SPEC-check-functions);
   what they refuse arrives as the status of the export. */
typedef int32_t (*voucher_price_fn)(int32_t, int32_t, const char *, int32_t, int32_t *);
typedef int32_t (*voucher_note_fn)(int32_t, int32_t, const char *, int32_t, char *, int32_t,
                                   int32_t *);
/* parking.mls: `else`, an `if` that gives a value, `min` and `max` (SPEC-else-min-max). None of
   them has a shape of its own here. */
typedef int32_t (*fee_fn)(int32_t, bool, int32_t *);
typedef int32_t (*stay_fn)(int32_t, char *, int32_t, int32_t *);
typedef int32_t (*longest_full_fn)(const int32_t *, int32_t, int32_t, int32_t *);
/* settlement.mls: loops that end on a `break` (SPEC-break). */
typedef int32_t (*settle_fn)(const int32_t *, int32_t, int32_t *, int32_t, int32_t *);
typedef int32_t (*covered_fn)(const int32_t *, int32_t, int32_t, int32_t *);
/* route.mls: a list that grew, and a part of one (SPEC-growing-lists). */
typedef int32_t (*stops_fn)(const int32_t *, int32_t, int32_t, int32_t, int32_t *, int32_t,
                            int32_t *);
typedef int32_t (*best_items_fn)(const int32_t *, int32_t, int32_t, int32_t *, int32_t, int32_t *);
/* vans.mls: two lists out of one computation (SPEC-lists-among-results). */
typedef int32_t (*van_of_fn)(const int32_t *, int32_t, int32_t, int32_t *, int32_t, int32_t *);
typedef int32_t (*van_loads_fn)(const int32_t *, int32_t, int32_t, int32_t *, int32_t, int32_t *);
typedef int32_t (*page_fn)(const int32_t *, int32_t, int32_t, int32_t, int32_t *, int32_t,
                           int32_t *);
/* shapes.mls: the nine export shapes a wrong adapter reproduces without complaint. Their
   header was included here from N1 onward and none of them was ever CALLED by a C host - the
   values lived only behind hand-written transmutes in the Rust oracle, which is the emitter's
   belief written a second time. These types bind each call below to the header's own
   declaration, so the shape has an independent reader. */
typedef int32_t (*is_big_fn)(int32_t, bool *);
typedef int32_t (*bump_fn)(int32_t, int32_t *);
typedef int32_t (*answer_fn)(int32_t *);
typedef double (*pi_ish_fn)(void);
typedef int32_t (*span_fn)(int32_t, int32_t *, int32_t *);
typedef double (*split_fn)(double, double *, bool *);
typedef int32_t (*grade_fn)(int32_t, int32_t *, int32_t *);
typedef int32_t (*code_of_fn)(const char *, int32_t *);

/* These are the teeth: each pointer type must be *identical* to the type of the function the
   generated header declares. `_Generic` selects on the declaration's own type and the whole
   expression is unevaluated, so this is a pure compile-time check that links nothing. Change
   a generated signature and the C host stops building instead of silently calling through a
   mismatched pointer. */
_Static_assert(_Generic(&ml_module_abi_version, abi_version_fn: 1, default: 0),
               "generated ml_module_abi_version signature changed");
/* One module's fingerprint export stands for the shape of all of them: the name now carries
   the module (SPEC-qualified-iface-hash) so there is no single symbol left to check, and
   naming all eighteen here would assert the same `uint64_t (*)(void)` eighteen times. What
   this still catches is the shape CHANGING - which is what the check is for. */
_Static_assert(_Generic(&ml_iface_hash_discount, iface_hash_fn: 1, default: 0),
               "generated ml_iface_hash_<module> signature changed");
_Static_assert(_Generic(&mlx_discount, discount_fn: 1, default: 0),
               "generated mlx_discount signature changed");
_Static_assert(_Generic(&mlx_safe_div, safe_div_fn: 1, default: 0),
               "generated mlx_safe_div signature changed");
_Static_assert(_Generic(&mlx_sum_to, sum_to_fn: 1, default: 0),
               "generated mlx_sum_to signature changed");
_Static_assert(_Generic(&mlx_negate_if, negate_if_fn: 1, default: 0),
               "generated mlx_negate_if signature changed");
_Static_assert(_Generic(&mlx_count_bounded, count_bounded_fn: 1, default: 0),
               "generated mlx_count_bounded signature changed");
_Static_assert(_Generic(&mlx_discount4, discount4_fn: 1, default: 0),
               "generated mlx_discount4 signature changed");
_Static_assert(_Generic(&mlx_line_total, line_total_fn: 1, default: 0),
               "generated mlx_line_total signature changed");
_Static_assert(_Generic(&mlx_boxes, boxes_fn: 1, default: 0),
               "generated mlx_boxes signature changed");
_Static_assert(_Generic(&mlx_boxes_checked, boxes_checked_fn: 1, default: 0),
               "generated mlx_boxes_checked signature changed");
/* An out-param must reach C as a POINTER. If the generator ever emitted it by value again,
   these two would stop matching and the host would fail to compile - which is the whole
   point: the bug this slice fixes was a signature that looked right and was not. */
_Static_assert(_Generic(&mlx_commission, commission_fn: 1, default: 0),
               "generated mlx_commission signature changed");
_Static_assert(_Generic(&mlx_commission_checked, commission_checked_fn: 1, default: 0),
               "generated mlx_commission_checked signature changed");
_Static_assert(_Generic(&mlx_deduction, unary_f64_fn: 1, default: 0),
               "generated mlx_deduction signature changed");
/* The four rounding builtins are called through `unary_f64_fn` too, and were the one place
   this file's headline claim - "each function pointer type below is checked against the
   header's own declaration" - was not true. `mlx_deduction` carried the whole typedef, so a
   change to `mlx_fl`'s generated shape alone would have left this file compiling and calling
   through a prototype the module no longer has. Four asserts, and the claim is true again. */
/* The nine shapes. Each pointer type is bound to the header's own declaration here, which is
   the check the Rust oracle structurally cannot make: a transmute asserts nothing about the
   artifact, it just reinterprets it. */
_Static_assert(_Generic(&mlx_is_big, is_big_fn: 1, default: 0),
               "generated mlx_is_big signature changed");
_Static_assert(_Generic(&mlx_bump, bump_fn: 1, default: 0),
               "generated mlx_bump signature changed");
_Static_assert(_Generic(&mlx_answer, answer_fn: 1, default: 0),
               "generated mlx_answer signature changed");
_Static_assert(_Generic(&mlx_pi_ish, pi_ish_fn: 1, default: 0),
               "generated mlx_pi_ish signature changed");
_Static_assert(_Generic(&mlx_span, span_fn: 1, default: 0),
               "generated mlx_span signature changed");
_Static_assert(_Generic(&mlx_split, split_fn: 1, default: 0),
               "generated mlx_split signature changed");
_Static_assert(_Generic(&mlx_grade, grade_fn: 1, default: 0),
               "generated mlx_grade signature changed");
_Static_assert(_Generic(&mlx_code_of, code_of_fn: 1, default: 0),
               "generated mlx_code_of signature changed");
_Static_assert(_Generic(&mlx_tag, int_to_str_fn: 1, default: 0),
               "generated mlx_tag signature changed");
_Static_assert(_Generic(&mlx_fl, unary_f64_fn: 1, default: 0),
               "generated mlx_fl signature changed");
_Static_assert(_Generic(&mlx_ce, unary_f64_fn: 1, default: 0),
               "generated mlx_ce signature changed");
_Static_assert(_Generic(&mlx_ro, unary_f64_fn: 1, default: 0),
               "generated mlx_ro signature changed");
_Static_assert(_Generic(&mlx_tr, unary_f64_fn: 1, default: 0),
               "generated mlx_tr signature changed");
/* SPEC-string-input DP-S1: a string parameter must reach C as `const char*`. If the generator ever emitted a
   pointer+length pair, or a plain char*, these stop compiling - which is the point: the shape
   appears at every host call site, so it has to be caught at the boundary, not at runtime. */
_Static_assert(_Generic(&mlx_vat_rate, vat_rate_fn: 1, default: 0),
               "generated mlx_vat_rate signature changed");
_Static_assert(_Generic(&mlx_issuer_of, issuer_of_fn: 1, default: 0),
               "generated mlx_issuer_of signature changed");
_Static_assert(_Generic(&mlx_is_export_item, is_export_item_fn: 1, default: 0),
               "generated mlx_is_export_item signature changed");
/* The Q12 buffer triple must reach C as `char*, int32_t, int32_t*` and the function must
   return the STATUS, not the string. Getting any of the three slots wrong is the kind of
   defect that still compiles and still produces a plausible number, so it is pinned here at
   compile time rather than discovered by reading bytes. */
_Static_assert(_Generic(&mlx_carrier_name, carrier_name_fn: 1, default: 0),
               "generated mlx_carrier_name signature changed");
_Static_assert(_Generic(&mlx_carrier_label, carrier_label_fn: 1, default: 0),
               "generated mlx_carrier_label signature changed");
/* A span must be indistinguishable from any other string return at the boundary. If
   `byte_slice` had leaked anything into the ABI - an offset, a length, a second buffer -
   these would stop matching the shape a C author already knows. */
_Static_assert(_Generic(&mlx_bank_code, bank_code_fn: 1, default: 0),
               "generated mlx_bank_code signature changed");
_Static_assert(_Generic(&mlx_masked, bank_code_fn: 1, default: 0),
               "generated mlx_masked signature changed");
_Static_assert(_Generic(&mlx_is_kookmin, is_bank_fn: 1, default: 0),
               "generated mlx_is_kookmin signature changed");
_Static_assert(_Generic(&mlx_status_label, label_fn: 1, default: 0),
               "generated mlx_status_label signature changed");
/* The fallible-calls slice must not touch the C ABI at all: a function that propagates a
   helper's status is declared exactly like any other D17 fallible export. If the internal
   Result shape ever leaked into the boundary, these two would stop matching. */
_Static_assert(_Generic(&mlx_unit_price, unit_price_fn: 1, default: 0),
               "generated mlx_unit_price signature changed");
_Static_assert(_Generic(&mlx_line_check, line_check_fn: 1, default: 0),
               "generated mlx_line_check signature changed");
/* A BUILT string must reach C with the same three slots a borrowed one used. If the slice had
   leaked its lowering into the boundary - a length in, a pointer out, anything - these stop
   compiling, which is the cheapest place to find out. */
_Static_assert(_Generic(&mlx_full_name, full_name_fn: 1, default: 0),
               "generated mlx_full_name signature changed");
_Static_assert(_Generic(&mlx_receipt_line, receipt_line_fn: 1, default: 0),
               "generated mlx_receipt_line signature changed");
_Static_assert(_Generic(&mlx_label, int_to_str_fn: 1, default: 0),
               "generated mlx_label signature changed");
_Static_assert(_Generic(&mlx_cart_total, two_i32_fallible_fn: 1, default: 0),
               "generated mlx_cart_total signature changed");
_Static_assert(_Generic(&mlx_cart_points, two_i32_fallible_fn: 1, default: 0),
               "generated mlx_cart_points signature changed");
_Static_assert(_Generic(&mlx_cart_label, cart_label_fn: 1, default: 0),
               "generated mlx_cart_label signature changed");
_Static_assert(_Generic(&mlx_cart_parts, cart_parts_fn: 1, default: 0),
               "generated mlx_cart_parts signature changed");
_Static_assert(_Generic(&mlx_parcel_window, cart_label_fn: 1, default: 0),
               "generated mlx_parcel_window signature changed");
_Static_assert(_Generic(&mlx_parcel_receipt, cart_label_fn: 1, default: 0),
               "generated mlx_parcel_receipt signature changed");
_Static_assert(_Generic(&mlx_parcel_notice, parcel_notice_fn: 1, default: 0),
               "generated mlx_parcel_notice signature changed");
_Static_assert(_Generic(&mlx_voucher_price, voucher_price_fn: 1, default: 0),
               "generated mlx_voucher_price signature changed");
_Static_assert(_Generic(&mlx_voucher_note, voucher_note_fn: 1, default: 0),
               "generated mlx_voucher_note signature changed");
_Static_assert(_Generic(&mlx_fee, fee_fn: 1, default: 0), "generated mlx_fee signature changed");
_Static_assert(_Generic(&mlx_stay, stay_fn: 1, default: 0), "generated mlx_stay signature changed");
_Static_assert(_Generic(&mlx_settle, settle_fn: 1, default: 0),
               "generated mlx_settle signature changed");
_Static_assert(_Generic(&mlx_covered, covered_fn: 1, default: 0),
               "generated mlx_covered signature changed");
_Static_assert(_Generic(&mlx_longest_full, longest_full_fn: 1, default: 0),
               "generated mlx_longest_full signature changed");

static int failures = 0;

static void check(int ok, const char *what) {
    if (ok) {
        printf("  ok   %s\n", what);
    } else {
        printf("  FAIL %s\n", what);
        failures++;
    }
}

static HMODULE load_raw(const char *dir, const char *name) {
    char path[MAX_PATH];
    if (snprintf(path, sizeof path, "%s\\%s", dir, name) >= (int)sizeof path) {
        printf("  FAIL path too long for %s\n", name);
        failures++;
        return NULL;
    }
    HMODULE m = LoadLibraryA(path);
    if (m == NULL) {
        printf("  FAIL LoadLibraryA(%s) -> error %lu\n", path, GetLastError());
        failures++;
    }
    return m;
}

/* The load-time gate (DP-H8/H9). Returns 1 only if the module is the one this host was
 * built against.
 *
 * Both halves matter and neither is decoration:
 *   - the ABI version was already a documented host duty, but HOST_ABI recorded the
 *     rejection path as unimplemented; here it is implemented.
 *   - the interface fingerprint is the half the version cannot do. Two modules with
 *     incompatible signatures report the same version, export the same names, and resolve
 *     identically - measured, with a wrong return value in one case and 0xC0000005 in the
 *     other (SPEC-iface-hash section 0.1).
 *
 * Deliberately silent about WHAT differs beyond the numbers: the host is not a diagnostic
 * tool for the module author, and printing signatures would leak the module's surface. */
static int gate(HMODULE m, const char *name, unsigned long expected_abi, uint64_t pinned) {
    /* The fingerprint export carries the module's name (SPEC-qualified-iface-hash). The
     * module name is the source file's stem, which is also the stem of the `.dll` this host
     * was handed - so the symbol is DERIVED here, once, instead of being repeated beside
     * every load() call where it could drift from the file name next to it.
     *
     * A dynamic host does not need the rename: it resolves per HMODULE, so an unqualified
     * name never collided here. It follows the linked host because a module exports one set
     * of names to both. */
    /* Sized from the compiler's bound, not from a round number chosen here - see
       ML_MAX_MODULE_NAME at the top of this file. `sizeof "ml_iface_hash_"` already counts
       the NUL, so the sum carries the terminator. */
    char symbol[sizeof "ml_iface_hash_" + ML_MAX_MODULE_NAME];
    size_t stem = strcspn(name, ".");
    int written = snprintf(symbol, sizeof symbol, "ml_iface_hash_%.*s", (int)stem, name);
    if (written < 0 || (size_t)written >= sizeof symbol) {
        printf("  refuse %s: module name too long to form its fingerprint symbol\n", name);
        return 0;
    }

    abi_version_fn abi = (abi_version_fn)(void *)GetProcAddress(m, "ml_module_abi_version");
    iface_hash_fn hash = (iface_hash_fn)(void *)GetProcAddress(m, symbol);
    if (abi == NULL || hash == NULL) {
        printf("  refuse %s: a reserved symbol is missing\n", name);
        return 0;
    }
    if (abi() != (uint32_t)expected_abi) {
        printf("  refuse %s: module abi %u, host built for %lu\n", name, abi(), expected_abi);
        return 0;
    }
    if (hash() != pinned) {
        printf("  refuse %s: interface %016llX, header pinned %016llX\n", name,
               (unsigned long long)hash(), (unsigned long long)pinned);
        return 0;
    }
    return 1;
}

/* Every module this host loads passes the gate before a single call is made. Before the
 * fingerprint slice (#105) only discount.dll and safe_div.dll compared even the version;
 * the other eleven of the thirteen then in the corpus compared nothing. The corpus has
 * grown since (receipt.dll arrived with #108) and the invariant is the sentence above,
 * not the count: no module is called until gate() has passed. doc_claims.rs ties the
 * count stated in SECURITY.md and HOST_ABI.md to the load() calls below. */
static HMODULE load(const char *dir, const char *name, unsigned long expected_abi,
                    uint64_t pinned) {
    HMODULE m = load_raw(dir, name);
    if (m == NULL) {
        return NULL;
    }
    if (!gate(m, name, expected_abi, pinned)) {
        FreeLibrary(m);
        printf("  FAIL %s did not pass the load-time gate\n", name);
        failures++;
        return NULL;
    }
    printf("  ok   %s passed the abi + interface gate\n", name);
    return m;
}

static FARPROC sym(HMODULE m, const char *name) {
    FARPROC p = GetProcAddress(m, name);
    if (p == NULL) {
        printf("  FAIL GetProcAddress(%s) -> error %lu\n", name, GetLastError());
        failures++;
    }
    return p;
}

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: host <artifact_dir> <expected_abi_version>\n");
        return 2;
    }
    const char *dir = argv[1];
    unsigned long expected_abi = strtoul(argv[2], NULL, 10);

    printf("mathless c host: loading from %s\n", dir);

    /* --- discount.dll: the scalar happy path (SPEC section 3-B) --- */
    HMODULE d = load(dir, "discount.dll", expected_abi, ML_DISCOUNT_IFACE_HASH);
    if (d == NULL) {
        return 1;
    }
    abi_version_fn d_abi = (abi_version_fn)sym(d, "ml_module_abi_version");
    discount_fn discount = (discount_fn)sym(d, "mlx_discount");
    if (d_abi && discount) {
        check(d_abi() == (uint32_t)expected_abi, "discount.dll ml_module_abi_version");
        check(discount(100.0, true) == 90.0, "mlx_discount(100, true) == 90");
        check(discount(100.0, false) == 100.0, "mlx_discount(100, false) == 100");
    }

    /* --- safe_div.dll: the D17 error path, status + out-param --- */
    HMODULE s = load(dir, "safe_div.dll", expected_abi, ML_SAFE_DIV_IFACE_HASH);
    if (s == NULL) {
        return 1;
    }
    abi_version_fn s_abi = (abi_version_fn)sym(s, "ml_module_abi_version");
    safe_div_fn safe_div = (safe_div_fn)sym(s, "mlx_safe_div");
    if (s_abi && safe_div) {
        check(s_abi() == (uint32_t)expected_abi, "safe_div.dll ml_module_abi_version");

        double out = -1.0;
        int32_t status = safe_div(10.0, 2.0, &out);
        check(status == 0, "safe_div(10, 2) status == 0");
        check(out == 5.0, "safe_div(10, 2) writes 5 through the out-param");

        /* On failure the module must leave the out-param untouched (D17). */
        double untouched = 12345.0;
        status = safe_div(1.0, 0.0, &untouched);
        check(status == ML_SAFE_DIV_ERR_DIV_BY_ZERO, "safe_div(1, 0) status == ML_SAFE_DIV_ERR_DIV_BY_ZERO");
        check(untouched == 12345.0, "safe_div(1, 0) leaves the out-param untouched");
    }

    /* --- sum_to.dll: a loop. Until the `while` slice every Mathless function terminated
       trivially; this call is the first one whose return depends on the loop finishing. --- */
    HMODULE w = load(dir, "sum_to.dll", expected_abi, ML_SUM_TO_IFACE_HASH);
    if (w == NULL) {
        return 1;
    }
    sum_to_fn sum_to = (sum_to_fn)sym(w, "mlx_sum_to");
    if (sum_to) {
        check(sum_to(10) == 55, "sum_to(10) == 55 (loop accumulates)");
        check(sum_to(0) == 0, "sum_to(0) == 0 (body runs zero times)");
    }

    /* --- negate_if.dll: unary `-` and `!`. --- */
    HMODULE u = load(dir, "negate_if.dll", expected_abi, ML_NEGATE_IF_IFACE_HASH);
    if (u == NULL) {
        return 1;
    }
    negate_if_fn negate_if = (negate_if_fn)sym(u, "mlx_negate_if");
    if (negate_if) {
        check(negate_if(7, false) == 7, "negate_if(7, false) == 7 (!flip)");
        check(negate_if(7, true) == -7, "negate_if(7, true) == -7 (unary minus)");
    }

    /* --- count_bounded.dll: two conditions in one loop header (`&&`). --- */
    HMODULE l = load(dir, "count_bounded.dll", expected_abi, ML_COUNT_BOUNDED_IFACE_HASH);
    if (l == NULL) {
        return 1;
    }
    count_bounded_fn count_bounded = (count_bounded_fn)sym(l, "mlx_count_bounded");
    if (count_bounded) {
        check(count_bounded(10, 3) == 3, "count_bounded(10, 3) == 3 (cap stops it)");
        check(count_bounded(3, 10) == 3, "count_bounded(3, 10) == 3 (n stops it)");
    }

    /* --- discount4.dll: an internal helper decides the rate. The helper is NOT exported, so
       GetProcAddress must fail for it - that is the D04/D05 claim, checked from the host. --- */
    HMODULE h4 = load(dir, "discount4.dll", expected_abi, ML_DISCOUNT4_IFACE_HASH);
    if (h4 == NULL) {
        return 1;
    }
    discount4_fn discount4 = (discount4_fn)sym(h4, "mlx_discount4");
    if (discount4) {
        check(discount4(100.0, true) == 90.0, "discount4(100, true) == 90 (helper picked 0.9)");
        check(discount4(100.0, false) == 100.0, "discount4(100, false) == 100");
    }
    check(GetProcAddress(h4, "vip_rate") == NULL, "the internal helper is not exported");
    check(GetProcAddress(h4, "mlx_vip_rate") == NULL, "...not under the mlx_ prefix either");

    /* --- line_total.dll: a cast lets a count meet a price. --- */
    HMODULE lt = load(dir, "line_total.dll", expected_abi, ML_LINE_TOTAL_IFACE_HASH);
    if (lt == NULL) {
        return 1;
    }
    line_total_fn line_total = (line_total_fn)sym(lt, "mlx_line_total");
    if (line_total) {
        check(line_total(2.5, 4) == 10.0, "line_total(2.5, 4) == 10 (qty as f64)");
        check(line_total(2.5, 0) == 0.0, "line_total(2.5, 0) == 0");
    }

    /* --- pack.dll: i32 `/` and `%` are TOTAL. Both edge cases are the ones where C's own
       integer division is undefined behaviour, so a C host is exactly the right place to
       check that the module RETURNS a defined value instead of trapping. --- */
    HMODULE pk = load(dir, "pack.dll", expected_abi, ML_PACK_IFACE_HASH);
    if (pk == NULL) {
        return 1;
    }
    boxes_fn boxes = (boxes_fn)sym(pk, "mlx_boxes");
    boxes_fn loose = (boxes_fn)sym(pk, "mlx_loose");
    if (boxes && loose) {
        check(boxes(17, 5) == 3, "boxes(17, 5) == 3");
        check(loose(17, 5) == 2, "loose(17, 5) == 2");
        check(boxes(-17, 5) == -3, "boxes(-17, 5) == -3 (truncates toward zero)");
        check(loose(-17, 5) == -2, "loose(-17, 5) == -2 (sign follows the dividend)");
        /* The whole point of the slice: in C these two would be UB. */
        check(boxes(17, 0) == 0, "boxes(17, 0) == 0 (total, not a trap)");
        check(loose(17, 0) == 0, "loose(17, 0) == 0 (total, not a trap)");
        check(boxes(INT32_MIN, -1) == INT32_MIN, "boxes(INT32_MIN, -1) wraps to INT32_MIN");
        check(loose(INT32_MIN, -1) == 0, "loose(INT32_MIN, -1) == 0");
    }
    boxes_checked_fn boxes_checked = (boxes_checked_fn)sym(pk, "mlx_boxes_checked");
    if (boxes_checked) {
        int32_t out = -999;
        int32_t status = boxes_checked(17, 5, &out);
        check(status == 0, "boxes_checked(17, 5) status == 0");
        check(out == 3, "boxes_checked(17, 5) writes 3 through the out-param");

        int32_t untouched = -999;
        status = boxes_checked(17, 0, &untouched);
        check(status == ML_PACK_ERR_E_EMPTY_BOX, "boxes_checked(17, 0) status == ML_PACK_ERR_E_EMPTY_BOX");
        check(untouched == -999, "boxes_checked(17, 0) leaves the out-param untouched");

        /* SPEC-checked-arithmetic acceptance E: the one quotient with no i32 value. `boxes`
           above is the same `/` in an INFALLIBLE body and still wraps to INT32_MIN; the `!`
           body answers with the reserved status instead -- the rule belongs to the body. The
           name comes from pack.h, which declares it because this module can return it. */
        status = boxes_checked(INT32_MIN, -1, &untouched);
        check(status == ML_ST_OVERFLOW, "boxes_checked(INT32_MIN, -1) status == ML_ST_OVERFLOW");
        check(untouched == -999, "and it leaves the out-param untouched");
        status = boxes_checked(INT32_MIN, 1, &out);
        check(status == 0 && out == INT32_MIN, "boxes_checked(INT32_MIN, 1) is an answer");
    }

    /* --- commission.dll: a declared `out` parameter. The host allocates; the module writes
       through the pointer. This is the case that could not be expressed at all before. --- */
    HMODULE cm = load(dir, "commission.dll", expected_abi, ML_COMMISSION_IFACE_HASH);
    if (cm == NULL) {
        return 1;
    }
    commission_fn commission = (commission_fn)sym(cm, "mlx_commission");
    if (commission) {
        int32_t tier = -1;
        double fee = commission(500000.0, &tier);
        check(fee == 500000.0 * 0.03, "commission(500000) fee");
        check(tier == 1, "commission(500000) writes tier 1 through the out-param");

        tier = -1;
        fee = commission(9000000.0, &tier);
        check(fee == 9000000.0 * 0.07, "commission(9000000) fee");
        check(tier == 3, "commission(9000000) writes tier 3");
    }
    commission_checked_fn commission_checked =
        (commission_checked_fn)sym(cm, "mlx_commission_checked");
    if (commission_checked) {
        /* DP-O1: (inputs..., declared outs..., out_value). */
        int32_t tier = -1;
        double fee = -1.0;
        int32_t status = commission_checked(500000.0, &tier, &fee);
        check(status == 0, "commission_checked(500000) status == 0");
        check(tier == 1, "commission_checked writes the declared out");
        check(fee == 500000.0 * 0.03, "commission_checked writes out_value");

        /* The two outs below are NOT the same promise, and this said "DP-O3: a failure writes
           neither", which made them look like one.

           `fee` is `out_value`. The generated adapter writes it only on the Ok branch, so a
           failing call leaving it alone is a property of the wrapper (DP-E3) - and one this
           repository paid for: SPEC-export-wrappers line 172 records an adapter that DID write
           it on the failure path as the decisive evidence against that shape.

           `tier` is a DECLARED out, and there is no such guarantee. DP-O3 is a host contract -
           on a failing call the host must not READ any out - not a statement that the module
           left it alone. `hosts/rust-oracle/tests/out_params.rs` measures the other side of
           that with a module which assigns its out and then fails, which is legal Mathless.
           `commission.mls` happens to check its input first, so the sentinel survives here as
           a property of THAT program. */
        tier = -7;
        fee = -7.0;
        status = commission_checked(-1.0, &tier, &fee);
        check(status == ML_COMMISSION_ERR_E_NEGATIVE, "commission_checked(-1) status == ML_COMMISSION_ERR_E_NEGATIVE");
        check(tier == -7, "commission_checked fails before assigning, so its declared out is untouched");
        check(fee == -7.0, "a failed call leaves out_value untouched (DP-E3, the adapter's own rule)");
    }

    /* --- deduction.dll: the rounding builtins. A C host is the right place to check these,
       because DP-R3 says they match <math.h> exactly - so this compares the module against
       the C library sitting right next to it, not against our own expectations. --- */
    HMODULE dd = load(dir, "deduction.dll", expected_abi, ML_DEDUCTION_IFACE_HASH);
    if (dd == NULL) {
        return 1;
    }
    unary_f64_fn deduction = (unary_f64_fn)sym(dd, "mlx_deduction");
    if (deduction) {
        check(deduction(3000000.0) == 135000.0, "deduction(3000000) == 135000");
        /* The whole reason for the slice: `(x) as i32 as f64` returned 2147483647 here. */
        check(deduction(50000000000.0) == 2250000000.0,
              "deduction(50000000000) == 2250000000 (no longer saturated)");
        check(deduction(1000000000000.0) == 45000000000.0,
              "deduction(1000000000000) == 45000000000");
    }
    unary_f64_fn fl = (unary_f64_fn)sym(dd, "mlx_fl");
    unary_f64_fn ce = (unary_f64_fn)sym(dd, "mlx_ce");
    unary_f64_fn ro = (unary_f64_fn)sym(dd, "mlx_ro");
    unary_f64_fn tr = (unary_f64_fn)sym(dd, "mlx_tr");
    if (fl && ce && ro && tr) {
        check(fl(2.6) == floor(2.6) && fl(-2.4) == floor(-2.4), "floor agrees with <math.h>");
        check(ce(2.4) == ceil(2.4) && ce(-2.6) == ceil(-2.6), "ceil agrees with <math.h>");
        check(ro(2.5) == round(2.5) && ro(-2.5) == round(-2.5), "round agrees with <math.h>");
        check(tr(2.9) == trunc(2.9) && tr(-2.9) == trunc(-2.9), "trunc agrees with <math.h>");
        /* The trap a naive `floor(x + 0.5)` falls into. */
        check(ro(0.49999999999999994) == round(0.49999999999999994),
              "round(0.49999999999999994) agrees with <math.h> (not 1)");
        /* Sign of zero - invisible to ==, so compare the bit patterns. */
        check(signbit(ce(-0.5)) == signbit(ceil(-0.5)), "ceil(-0.5) keeps the sign of zero");
        check(signbit(fl(-0.0)) == signbit(floor(-0.0)), "floor(-0.0) keeps the sign of zero");
    }

    /* --- vat.dll: string INPUT parameters (SPEC-string-input sections 3-B and 3-B2).
       A C host is the right place for this one: it passes ordinary C string literals, which
       is what DP-S1 chose the ABI for, and the comparison is byte equality up to the NUL. --- */
    HMODULE vt = load(dir, "vat.dll", expected_abi, ML_VAT_IFACE_HASH);
    if (vt == NULL) {
        return 1;
    }
    vat_rate_fn vat_rate = (vat_rate_fn)sym(vt, "mlx_vat_rate");
    issuer_of_fn issuer_of = (issuer_of_fn)sym(vt, "mlx_issuer_of");
    is_export_item_fn is_export_item = (is_export_item_fn)sym(vt, "mlx_is_export_item");
    if (vat_rate && issuer_of && is_export_item) {
        check(vat_rate("KR") == 0.1, "vat_rate(\"KR\") == 0.1");
        check(vat_rate("JP") == 0.08, "vat_rate(\"JP\") == 0.08");
        check(vat_rate("US") == 0.0, "vat_rate(\"US\") == 0.0 (falls through)");

        /* Section 3-B2 - each of these passes under some looser comparison. */
        check(vat_rate("kr") == 0.0, "vat_rate(\"kr\") == 0.0 (case matters)");
        check(vat_rate("") == 0.0, "vat_rate(\"\") == 0.0");
        check(vat_rate("KRW") == 0.0, "vat_rate(\"KRW\") == 0.0 (longer is not a match)");
        check(vat_rate("K") == 0.0, "vat_rate(\"K\") == 0.0 (a prefix is not a match)");

        /* The NUL ends it: a buffer with garbage after the terminator still matches "KR".
           Built here rather than written as a literal so the trailing bytes are certainly
           present in memory. */
        char padded[8] = {'K', 'R', '\0', 'Z', 'Z', 'Z', 'Z', 'Z'};
        check(vat_rate(padded) == 0.1, "vat_rate(\"KR\\0ZZZZZ\") == 0.1 (stops at the NUL)");

        check(issuer_of("4") == 1, "issuer_of(\"4\") == 1");
        check(issuer_of("51") == 2, "issuer_of(\"51\") == 2");
        check(issuer_of("5") == 0, "issuer_of(\"5\") == 0 (\"5\" is not \"51\")");

        /* `!=` is the negated loop, so it needs its own value. */
        check(is_export_item("DOM") == false, "is_export_item(\"DOM\") == false");
        check(is_export_item("EXP") == true, "is_export_item(\"EXP\") == true");
    }

    /* --- carrier.dll: the Q12 caller-allocates protocol (SPEC-string-return section 3-D).
       A C host is where this one belongs: the host owns the buffer, and the two-call probe is
       an idiom a C author already knows from GetUserNameA / snprintf. Note the buffers are
       ZEROED before every call - DP-T2 chose "the module writes nothing on failure" over the
       Annex K fail-safe, so a correct host does not read a buffer it did not initialise. That
       is the habit this example is here to show. --- */
    HMODULE cr = load(dir, "carrier.dll", expected_abi, ML_CARRIER_IFACE_HASH);
    if (cr == NULL) {
        return 1;
    }
    carrier_name_fn carrier_name = (carrier_name_fn)sym(cr, "mlx_carrier_name");
    carrier_label_fn carrier_label = (carrier_label_fn)sym(cr, "mlx_carrier_label");
    if (carrier_name && carrier_label) {
        char buf[64];
        int32_t needed;
        int32_t st;

        /* Section 3-B: the ordinary call. `needed` counts the NUL, so "UPS Ground" is 11. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        st = carrier_name("UPSN", buf, (int32_t)sizeof buf, &needed);
        check(st == 0, "carrier_name(\"UPSN\") status == 0");
        check(strcmp(buf, "UPS Ground") == 0, "carrier_name(\"UPSN\") writes \"UPS Ground\"");
        check(needed == 11, "needed == 11 (10 characters + the NUL)");

        /* Section 3-B2: truncation is a FAILURE, and nothing is written. The canary here is
           the zero fill: a partial copy would leave "UPS" in the buffer. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        st = carrier_name("UPSN", buf, 4, &needed);
        check(st == ML_ST_INSUFFICIENT_BUFFER, "cap = 4 -> ML_ST_INSUFFICIENT_BUFFER");
        check(buf[0] == '\0', "a truncated call writes nothing");
        check(needed == 11, "and reports the exact size to allocate");

        /* Section 3-B3: the probe. `ml_buf` may be NULL exactly when `ml_cap` is 0 (DP-T7),
           and the answer is in the same unit as the capacity, so the retry always fits. */
        needed = -7;
        st = carrier_name("UPSN", NULL, 0, &needed);
        check(st == ML_ST_INSUFFICIENT_BUFFER, "probe (NULL, 0) does not crash");
        check(needed == 11, "probe reports 11");
        char *exact = (char *)malloc((size_t)needed);
        if (exact != NULL) {
            memset(exact, 0, (size_t)needed); /* same habit: never read what you did not write */
            int32_t again = -7;
            st = carrier_name("UPSN", exact, needed, &again);
            check(st == 0, "the probed size is enough (converges in two calls)");
            check(strcmp(exact, "UPS Ground") == 0, "and the second call fills it");
            free(exact);
        }

        /* Section 3-B4: exact fit is success; one less is truncation. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        check(carrier_name("UPSN", buf, 11, &needed) == 0, "cap == needed is success");
        memset(buf, 0, sizeof buf);
        needed = -7;
        check(carrier_name("UPSN", buf, 10, &needed) == ML_ST_INSUFFICIENT_BUFFER,
              "cap == needed - 1 is truncation (the NUL does not fit)");

        /* Section 3-B5: an empty result is a value. `needed` is 1, never 0. */
        memset(buf, 0xAA, sizeof buf);
        needed = -7;
        st = carrier_name("NONE", buf, 1, &needed);
        check(st == 0, "an empty result is a success");
        check(buf[0] == '\0' && needed == 1, "empty means one byte: the NUL");

        /* Section 3-B6: a domain error touches neither the buffer nor needed (DP-T8). */
        memset(buf, 0xAA, sizeof buf);
        needed = -7;
        st = carrier_name("ZZ99", buf, (int32_t)sizeof buf, &needed);
        check(st == ML_CARRIER_ERR_E_UNKNOWN_SCAC, "an unknown code is a positive D17 status");
        check((unsigned char)buf[0] == 0xAA, "a failed call writes no bytes");
        check(needed == -7, "and leaves *ml_needed alone");

        /* DP-O1: a declared out comes before the triple. */
        memset(buf, 0, sizeof buf);
        int32_t tier = -7;
        needed = -7;
        st = carrier_label("UPSN", &tier, buf, (int32_t)sizeof buf, &needed);
        check(st == 0 && tier == 1, "carrier_label writes the declared out first");
        check(strcmp(buf, "UPS Ground") == 0, "...and the string into the triple");
    }

    /* --- account.dll: a SPAN of the caller's own string (SPEC-string-slice acceptance L).
       The rule is the one the 2026-09-13 audit measured and could not express: the first
       three digits are the bank code, and until this slice the HOST had to cut them.

       What a C host adds over the oracle is the shape of the mistake. The source here is
       longer than every span on purpose - with `bank_code("123")` a writer that stopped at
       the source NUL would return exactly the same three bytes and this gate would pass over
       a wrong module. --- */
    HMODULE ac = load(dir, "account.dll", expected_abi, ML_ACCOUNT_IFACE_HASH);
    if (ac == NULL) {
        return 1;
    }
    bank_code_fn bank_code = (bank_code_fn)sym(ac, "mlx_bank_code");
    bank_code_fn account_body = (bank_code_fn)sym(ac, "mlx_account_body");
    bank_code_fn masked = (bank_code_fn)sym(ac, "mlx_masked");
    if (bank_code && account_body && masked) {
        char buf[64];
        int32_t needed;
        int32_t st;

        /* The span stops at `to`, not at the end of the string. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        st = bank_code("0881234567", buf, (int32_t)sizeof buf, &needed);
        check(st == 0, "bank_code status == 0");
        check(strcmp(buf, "088") == 0, "bank_code cuts three bytes, not the whole string");
        check(needed == 4, "three bytes plus the NUL - not 11");

        /* `byte_len(s)` as the end offset: the rest of the string. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        st = account_body("0881234567", buf, (int32_t)sizeof buf, &needed);
        check(st == 0 && strcmp(buf, "1234567") == 0, "account_body is everything after it");

        /* Two spans and a literal in one result, each bounded by its own length. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        st = masked("0881234567", buf, (int32_t)sizeof buf, &needed);
        check(st == 0, "masked status == 0");
        check(strcmp(buf, "088-****-4567") == 0, "two spans compose with a literal");

        /* The module checks the length itself, so a short account is a DOMAIN error, and
           D17 says that leaves the buffer and *ml_needed alone. */
        memset(buf, 0xAA, sizeof buf);
        needed = -7;
        st = bank_code("08", buf, (int32_t)sizeof buf, &needed);
        check(st == ML_ACCOUNT_ERR_E_SHORT_ACCOUNT, "a short account is a domain failure");
        check((unsigned char)buf[0] == 0xAA, "a failed call writes no bytes");
        check(needed == -7, "and leaves *ml_needed alone");

        /* The probe idiom is unchanged: a span is a string return like any other. */
        needed = -7;
        st = masked("0881234567", NULL, 0, &needed);
        check(st == ML_ST_INSUFFICIENT_BUFFER, "probe (NULL, 0) does not crash");
        check(needed == 14, "\"088-****-4567\" is 13 bytes plus the NUL");

        /* Comparing a span (SPEC-string-slice-compare acceptance K). The source is longer
           than the span, which is the acceptance criterion: a compare bounded by the source
           NUL would put all ten bytes against "004" and answer false. */
        is_bank_fn is_kookmin = (is_bank_fn)sym(ac, "mlx_is_kookmin");
        if (is_kookmin) {
            bool yes = false;
            st = is_kookmin("0041234567", &yes);
            check(st == 0 && yes, "is_kookmin(\"0041234567\") is true, not a suffix compare");
            yes = true;
            st = is_kookmin("0881234567", &yes);
            check(st == 0 && !yes, "a different bank code is false, and still status 0");

            /* The module guards the length itself, so a short account is its own DOMAIN
               error - the host can tell that apart from "not this bank", which is the whole
               reason the predicate is fallible rather than answering false. */
            yes = true;
            st = is_kookmin("00", &yes);
            check(st == ML_ACCOUNT_ERR_E_SHORT_ACCOUNT,
                  "too short to have a bank code is a domain failure, not `false`");
        }
    }

    /* --- claim.dll: a module that RETURNS UTF-8 (SPEC-non-ascii-literals acceptance J).
       Section 9-46's R6 could not be written at all before this: every status label was
       Korean, so the vocabulary had to live here, in the host, and adding one status meant
       changing two things.

       This file is ASCII (the doc_claims guard requires it), so the expected bytes are
       spelled as escapes rather than as characters. That is not a workaround - it is the
       point: the module carries the bytes, and nothing in the generated header or in this
       host has to be non-ASCII for that to work. --- */
    HMODULE clm = load(dir, "claim.dll", expected_abi, ML_CLAIM_IFACE_HASH);
    if (clm == NULL) {
        return 1;
    }
    label_fn status_label = (label_fn)sym(clm, "mlx_status_label");
    label_fn account_label = (label_fn)sym(clm, "mlx_account_label");
    if (status_label && account_label) {
        char buf[64];
        int32_t needed;
        int32_t st;

        /* The approved label is two Korean characters and SIX bytes. A host that sized this
           by character count would allocate three and be refused.

           This comment is ASCII, and that is not incidental: MSVC raised C4819 here the
           moment the label was pasted in as characters, under /WX, in code page 949 - the
           very warning DP-S4 cited. It is real, and STATUS section 9-51 measured where it
           actually applies: to hand-written C, never to the module's literals, which reach
           no artifact a C compiler reads. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        st = status_label("AP", buf, (int32_t)sizeof buf, &needed);
        check(st == 0, "status_label(\"AP\") status == 0");
        check(strcmp(buf, "\xEC\x8A\xB9\xEC\x9D\xB8") == 0,
              "status_label(\"AP\") returns the UTF-8 bytes of the Korean label");
        check(needed == 7, "needed counts BYTES: 6 + the NUL, not 3");

        /* The probe is the only correct way to size it, and it says 10 for three characters. */
        needed = -7;
        st = status_label("RV", NULL, 0, &needed);
        check(st == ML_ST_INSUFFICIENT_BUFFER, "probe (NULL, 0) does not crash");
        check(needed == 10, "three Korean characters are 9 bytes plus the NUL");

        /* Sizing by characters is a REFUSAL, never a short answer. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        st = status_label("RV", buf, 4, &needed);
        check(st == ML_ST_INSUFFICIENT_BUFFER, "cap = 4 is refused, not truncated");
        check(buf[0] == '\0', "and nothing was written");

        /* An unknown code is the module's own domain error - the vocabulary stayed there. */
        memset(buf, 0xAA, sizeof buf);
        needed = -7;
        st = status_label("ZZ", buf, (int32_t)sizeof buf, &needed);
        check(st == ML_CLAIM_ERR_E_UNKNOWN_STATUS, "an unknown code is a positive D17 status");
        check((unsigned char)buf[0] == 0xAA, "a failed call writes no bytes");

        /* A borrowed span concatenated with a Korean suffix: the concat path carries the
           bytes too, and the count is still bytes. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        st = account_label("0881234567", buf, (int32_t)sizeof buf, &needed);
        check(st == 0, "account_label status == 0");
        check(strcmp(buf, "088\xEB\xB2\x88 \xEA\xB3\x84\xEC\xA2\x8C") == 0,
              "a span plus a Korean suffix, byte for byte");
        check(needed == 14, "3 + 10 bytes plus the NUL");
    }

    /* --- money.dll: a number the MODULE formats (SPEC-fixed-decimals acceptance J).
       Section 9-53 measured the documented in-module workaround answering "1234.5" for
       1234.05, "0.-7" for -0.07 and "21474836.47" for fifty million, all with status 0. A C
       host is the right place to close that, for two reasons. The obvious one is that this is
       where the result is consumed. The other is the import table: if formatting had reached
       for snprintf, this host's link would be the first thing to notice, and the protection
       proxies SECURITY.md records would have moved. --- */
    HMODULE mny = load(dir, "money.dll", expected_abi, ML_MONEY_IFACE_HASH);
    if (mny == NULL) {
        return 1;
    }
    fixed_fn amount = (fixed_fn)sym(mny, "mlx_amount");
    fixed_fn labelled = (fixed_fn)sym(mny, "mlx_labelled");
    fixed_fn rate = (fixed_fn)sym(mny, "mlx_rate");
    if (amount && labelled && rate) {
        char buf[64];
        int32_t needed;
        int32_t st;
        /* An infinity, built through a volatile: MSVC refuses to COMPILE `1.0 / 0.0` as a
           constant expression (C2124), so the division has to survive to run time. */
        volatile double zero = 0.0;

        /* The five rows section 9-53 measured, in the host that would have shipped them. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        st = amount(1234.05, buf, (int32_t)sizeof buf, &needed);
        check(st == 0 && strcmp(buf, "1234.05") == 0, "the ten-jeon zero is not dropped");
        check(needed == 8, "seven bytes plus the NUL");

        memset(buf, 0, sizeof buf);
        st = amount(-0.07, buf, (int32_t)sizeof buf, &needed);
        check(st == 0 && strcmp(buf, "-0.07") == 0, "one sign, at the front");

        memset(buf, 0, sizeof buf);
        st = amount(50000000.0, buf, (int32_t)sizeof buf, &needed);
        check(st == 0 && strcmp(buf, "50000000.00") == 0, "no i32 saturation on the way out");

        /* A value that rounds to zero has no sign: "-0.00" would be the same defect as the
           "0.-7" above, one place further along. */
        memset(buf, 0, sizeof buf);
        st = amount(-0.004, buf, (int32_t)sizeof buf, &needed);
        check(st == 0 && strcmp(buf, "0.00") == 0, "a value rounding to zero is unsigned");

        /* A value with no decimal form is a status, and the buffer is left alone (D17). */
        memset(buf, 0xAA, sizeof buf);
        needed = -7;
        st = amount(1.0 / zero, buf, (int32_t)sizeof buf, &needed);
        check(st == ML_ST_INDEX_OUT_OF_RANGE, "infinity has no decimal form");
        check((unsigned char)buf[0] == 0xAA, "and a failed call writes no bytes");

        /* Past i64 once scaled: a status, not a wrapped number. This is the row section 9-53
           measured as "21474836.47" - five orders of magnitude out, silently - and it is the
           reason the lowering works in i64 rather than in the i32 the workaround reached for.
           The boundary itself is measured in the oracle; what matters here is that a C caller
           is TOLD rather than handed a plausible number. */
        memset(buf, 0xAA, sizeof buf);
        needed = -7;
        st = amount(1e300, buf, (int32_t)sizeof buf, &needed);
        check(st == ML_ST_INDEX_OUT_OF_RANGE, "past i64 is a status");
        check((unsigned char)buf[0] == 0xAA, "and writes no bytes either");

        /* Concatenated, and scaled: the two ordinary uses. */
        memset(buf, 0, sizeof buf);
        needed = -7;
        st = labelled(1234.05, buf, (int32_t)sizeof buf, &needed);
        check(st == 0 && strcmp(buf, "KRW 1234.05") == 0, "a formatted number is a piece");
        check(needed == 12, "the two sizing passes agree about a computed width");

        memset(buf, 0, sizeof buf);
        st = rate(0.0825, buf, (int32_t)sizeof buf, &needed);
        check(st == 0 && strcmp(buf, "8.3%") == 0, "one place, rounded away from zero");

        /* The probe, unchanged by any of this. */
        needed = -7;
        st = amount(50000000.0, NULL, 0, &needed);
        check(st == ML_ST_INSUFFICIENT_BUFFER, "probe (NULL, 0) does not crash");
        check(needed == 12, "and reports the exact size");
    }
    grouped_fn total_line = (grouped_fn)sym(mny, "mlx_total_line");
    if (total_line) {
        /* Thousands separators (SPEC-grouped-numbers acceptance I). Written by hand the way a
           reader would first try it, 1005 comes out as "1,5" with status 0. */
        char buf[64];
        int32_t needed = -7;
        memset(buf, 0, sizeof buf);
        int32_t st = total_line(1005, -999999.995, buf, (int32_t)sizeof buf, &needed);
        check(st == 0 && strcmp(buf, "1,005 items, KRW -1,000,000.00") == 0,
              "grouped after rounding, with the inner zeros and one sign");
        check(needed == 31, "the size counts the separators that rounding created");

        memset(buf, 0xAA, sizeof buf);
        st = total_line(1005, -999999.995, buf, 30, &needed);
        check(st == ML_ST_INSUFFICIENT_BUFFER, "one byte short is refused");
        check((unsigned char)buf[0] == 0xAA, "and writes no bytes");
    }

    /* --- quote.dll: a status propagated out of a reused internal helper
       (SPEC-fallible-calls section 3-D). What this proves from the C side is that the
       propagation is invisible here: `mlx_unit_price` looks and behaves like any other D17
       fallible export, and the code it returns is the helper's own. --- */
    HMODULE qt = load(dir, "quote.dll", expected_abi, ML_QUOTE_IFACE_HASH);
    if (qt == NULL) {
        return 1;
    }
    unit_price_fn unit_price = (unit_price_fn)sym(qt, "mlx_unit_price");
    line_check_fn line_check = (line_check_fn)sym(qt, "mlx_line_check");
    if (unit_price && line_check) {
        double v = -7.0;
        int32_t st = unit_price(100.0, 4, &v);
        check(st == 0, "unit_price(100, 4) status == 0");
        check(v == 25.0, "unit_price(100, 4) == 25");

        /* The helper's code, two levels down, arriving unchanged. */
        v = -7.0;
        st = unit_price(100.0, 0, &v);
        check(st == ML_QUOTE_ERR_E_BAD_QTY, "unit_price(100, 0) propagates ML_QUOTE_ERR_E_BAD_QTY");
        check(v == -7.0, "a propagated failure leaves out_value untouched");

        /* A declared out alongside a propagating call: written on success, and never reached
           on failure because the `try` left the function first. */
        int32_t tier = -7;
        int32_t iv = -7;
        st = line_check(5, &tier, &iv);
        check(st == 0 && tier == 1 && iv == 5, "line_check(5) writes both outs");

        tier = -7;
        iv = -7;
        st = line_check(0, &tier, &iv);
        check(st == ML_QUOTE_ERR_E_BAD_QTY, "line_check(0) propagates the helper's code");
        check(tier == -7, "the try exited before the out was assigned");
        check(iv == -7, "and out_value is untouched");
    }

    FreeLibrary(qt);
    FreeLibrary(cr);
    FreeLibrary(vt);
    FreeLibrary(dd);
    FreeLibrary(cm);
    FreeLibrary(pk);
    FreeLibrary(d);
    FreeLibrary(s);
    FreeLibrary(w);
    FreeLibrary(u);
    FreeLibrary(l);
    FreeLibrary(h4);
    FreeLibrary(lt);

    /* --- receipt.dll: strings the module BUILDS (SPEC-string-concat) --- */
    HMODULE rc = load(dir, "receipt.dll", expected_abi, ML_RECEIPT_IFACE_HASH);
    if (rc == NULL) {
        return 1;
    }
    {
        full_name_fn full_name = (full_name_fn)sym(rc, "mlx_full_name");
        receipt_line_fn rline = (receipt_line_fn)sym(rc, "mlx_receipt_line");
        int_to_str_fn label = (int_to_str_fn)sym(rc, "mlx_label");
        int_to_str_fn summary = (int_to_str_fn)sym(rc, "mlx_summary");
        if (full_name && rline && label && summary) {
            char b[64];
            int32_t need = -1;

            memset(b, 0, sizeof b);
            check(full_name("Gildong", "Hong", b, (int32_t)sizeof b, &need) == 0 &&
                      strcmp(b, "Hong Gildong") == 0,
                  "full_name concatenates two borrowed parameters");

            memset(b, 0, sizeof b);
            check(rline("WIDGET", 3, 15000, b, (int32_t)sizeof b, &need) == 0 &&
                      strcmp(b, "WIDGET x 3 = 45000") == 0,
                  "receipt_line builds digits the module produced");

            /* i32::MIN is the boundary that bites: it has no positive counterpart, so the
               magnitude has to be taken unsigned. A wrong answer here is a wrong invoice. */
            memset(b, 0, sizeof b);
            check(label(-2147483647 - 1, b, (int32_t)sizeof b, &need) == 0 &&
                      strcmp(b, "-2147483648") == 0,
                  "label(i32::MIN) renders exactly");
            memset(b, 0, sizeof b);
            check(label(0, b, (int32_t)sizeof b, &need) == 0 && strcmp(b, "0") == 0,
                  "label(0) is one digit, not none");

            /* Truncation by ONE byte: a failure that writes nothing (Q12, DP-T2 rejected).
               The canary is what makes "nothing" measurable rather than assumed. */
            unsigned char canary[64];
            memset(canary, 0xAA, sizeof canary);
            need = -1;
            int32_t st = rline("WIDGET", 3, 15000, (char *)canary, 18, &need);
            check(st < 0, "one byte short is a FAILURE, not a short success");
            check(need == 19, "needed is exact on the failure path too");
            int untouched = 1;
            for (size_t i = 0; i < sizeof canary; i++) {
                if (canary[i] != 0xAA) {
                    untouched = 0;
                    break;
                }
            }
            check(untouched, "a failed build writes not one byte of the buffer");

            /* The probe still converges in two calls when the result is built. */
            need = -1;
            check(rline("WIDGET", 3, 15000, NULL, 0, &need) < 0 && need == 19,
                  "probe with cap 0 and a NULL buffer reports the exact length");

            /* A domain failure leaves the buffer alone as well (D17). */
            memset(canary, 0xAA, sizeof canary);
            check(summary(0, (char *)canary, (int32_t)sizeof canary, &need) == ML_RECEIPT_ERR_E_NO_ITEMS,
                  "summary(0) reports the declared domain code");
            untouched = 1;
            for (size_t i = 0; i < sizeof canary; i++) {
                if (canary[i] != 0xAA) {
                    untouched = 0;
                    break;
                }
            }
            check(untouched, "a domain failure writes nothing either");
        }
    }
    FreeLibrary(rc);

    /* --- cart.dll: internal functions with several results (SPEC-several-results) ---
     * Nothing about them reaches this file: the four signatures are ordinary ones. What is
     * measured is that the numbers one internal call hands back arrive here unexchanged. */
    HMODULE ct = load(dir, "cart.dll", expected_abi, ML_CART_IFACE_HASH);
    if (ct == NULL) {
        return 1;
    }
    {
        two_i32_fallible_fn total = (two_i32_fallible_fn)sym(ct, "mlx_cart_total");
        two_i32_fallible_fn points = (two_i32_fallible_fn)sym(ct, "mlx_cart_points");
        cart_label_fn clabel = (cart_label_fn)sym(ct, "mlx_cart_label");
        cart_parts_fn parts = (cart_parts_fn)sym(ct, "mlx_cart_parts");
        if (total && points && clabel && parts) {
            int32_t v = -7;
            int32_t ship = -7;
            check(total(10000, 2, &v) == 0 && v == 23000, "cart_total(10000, 2) == 23000");
            check(total(25000, 2, &v) == 0 && v == 50000, "cart_total(25000, 2) ships free");
            check(parts(10000, 2, &ship, &v) == 0 && v == 20000 && ship == 3000,
                  "cart_parts gives goods as the value and shipping through the out");
            /* The export the host has just called, called by the module. */
            check(points(10000, 2, &v) == 0 && v == 200, "cart_points reads goods, not shipping");

            v = -7;
            check(total(10000, 0, &v) == ML_CART_ERR_E_BAD_QTY && v == -7,
                  "a failure two calls down arrives with its own code and writes nothing");
            check(total(2147483647, 2, &v) == ML_ST_OVERFLOW && v == -7,
                  "a result past i32 is ML_ST_OVERFLOW");

            char b[64];
            int32_t need = -1;
            memset(b, 0, sizeof b);
            check(clabel(10000, 2, b, (int32_t)sizeof b, &need) == 0 &&
                      strncmp(b, "20,000", 6) == 0 && strstr(b, " 3,000") != NULL &&
                      need == (int32_t)strlen(b) + 1,
                  "cart_label writes goods first and shipping second");
        }
    }
    FreeLibrary(ct);

    /* --- parcel.dll: internal functions that return text (SPEC-text-functions) ---
     * One sentence is written by five functions of the module, into one buffer: this one. */
    HMODULE pa = load(dir, "parcel.dll", expected_abi, ML_PARCEL_IFACE_HASH);
    if (pa == NULL) {
        return 1;
    }
    {
        cart_label_fn window = (cart_label_fn)sym(pa, "mlx_parcel_window");
        cart_label_fn paid = (cart_label_fn)sym(pa, "mlx_parcel_receipt");
        parcel_notice_fn notice = (parcel_notice_fn)sym(pa, "mlx_parcel_notice");
        if (window && paid && notice) {
            char b[64];
            int32_t need = -1;
            memset(b, 'Z', sizeof b);
            check(window(545, 1110, b, (int32_t)sizeof b, &need) == 0 &&
                      strcmp(b, "09:05-18:30") == 0 && need == 12 && b[12] == 'Z',
                  "parcel_window(545, 1110) is \"09:05-18:30\" and nothing past its NUL");
            /* The export the host has just called, called by the module. The bytes of the
               currency are UTF-8, so they are not spelled here. */
            memset(b, 'Z', sizeof b);
            check(notice("Kim", 700, 545, 1110, b, (int32_t)sizeof b, &need) == 0 &&
                      strncmp(b, "Kim 09:05-18:30 (3,500", 22) == 0 &&
                      need == (int32_t)strlen(b) + 1 && b[need] == 'Z',
                  "parcel_notice joins the pieces of five functions in order");

            /* Q12 with a length no single function knows: the probe, one byte short, exact. */
            int32_t probed = -1;
            check(notice("Kim", 700, 545, 1110, NULL, 0, &probed) == ML_ST_INSUFFICIENT_BUFFER &&
                      probed == need,
                  "a NULL probe tells the whole length");
            memset(b, 'Z', sizeof b);
            check(notice("Kim", 700, 545, 1110, b, need - 1, &probed) ==
                          ML_ST_INSUFFICIENT_BUFFER &&
                      probed == need && b[0] == 'Z' && b[need - 2] == 'Z',
                  "one byte short writes nothing");
            check(notice("Kim", 700, 545, 1110, b, need, &probed) == 0 && probed == need &&
                      b[need - 1] == '\0' && b[need] == 'Z',
                  "the exact length succeeds");

            /* The last piece of a function that is itself the second piece. */
            memset(b, 'Z', sizeof b);
            probed = -7;
            check(notice("Kim", 700, 545, 1440, b, (int32_t)sizeof b, &probed) ==
                          ML_PARCEL_ERR_E_BAD_TIME &&
                      probed == -7 && b[0] == 'Z',
                  "a failure in the deepest piece keeps its code and writes nothing");
            check(paid(700, 5000, b, (int32_t)sizeof b, &need) == 0 &&
                      strncmp(b, "5,000", 5) == 0 && strstr(b, " - 3,500") != NULL &&
                      strstr(b, " = 1,500") != NULL,
                  "parcel_receipt calls one function three times in one line");
        }
    }
    FreeLibrary(pa);

    /* --- voucher.dll: functions without a result (SPEC-check-functions) ---
     * Two exports share one check, two calls deep. Each refusal is asked of both. */
    HMODULE vo = load(dir, "voucher.dll", expected_abi, ML_VOUCHER_IFACE_HASH);
    if (vo == NULL) {
        return 1;
    }
    {
        voucher_price_fn price = (voucher_price_fn)sym(vo, "mlx_voucher_price");
        voucher_note_fn note = (voucher_note_fn)sym(vo, "mlx_voucher_note");
        if (price && note) {
            int32_t v = -7;
            char b[48];
            int32_t need = -7;
            check(price(1200, 3, "V-2026", 1231, &v) == 0 && v == 3240,
                  "voucher_price passes both checks and answers");
            check(price(1200, 3, "", 9999, &v) == 0 && v == 3600,
                  "a check that returns early lets the caller go on");

            static const struct {
                int32_t qty;
                const char *code;
                int32_t day;
                int32_t status;
            } refused[] = {
                {0, "V-2026", 1231, ML_VOUCHER_ERR_E_BAD_QTY},
                {100, "nope", 9999, ML_VOUCHER_ERR_E_BAD_QTY},
                {1, "V-20260", 1231, ML_VOUCHER_ERR_E_BAD_CODE},
                {1, "X-2026", 1231, ML_VOUCHER_ERR_E_BAD_CODE},
                {1, "V-2026", 1232, ML_VOUCHER_ERR_E_TOO_LATE},
            };
            int same = 1;
            for (size_t i = 0; i < sizeof refused / sizeof refused[0]; i++) {
                v = -7;
                need = -7;
                memset(b, 'Z', sizeof b);
                int32_t p = price(1200, refused[i].qty, refused[i].code, refused[i].day, &v);
                int32_t n = note(1200, refused[i].qty, refused[i].code, refused[i].day, b,
                                 (int32_t)sizeof b, &need);
                same = same && p == refused[i].status && n == refused[i].status && v == -7 &&
                       need == -7 && b[0] == 'Z';
            }
            check(same, "both exports refuse with the same code and write nothing");
            check(note(1200, 3, "V-2026", 1231, b, (int32_t)sizeof b, &need) == 0 &&
                      strcmp(b, "3 x 1200 -10% (V-2026)") == 0,
                  "voucher_note answers");
            v = -7;
            check(price(1073741824, 2, "", 0, &v) == ML_ST_OVERFLOW && v == -7,
                  "what follows the checks still overflows as before");
        }
    }
    FreeLibrary(vo);

    /* --- parking.dll: `else`, a value `if`, `min` and `max` (SPEC-else-min-max) --- */
    HMODULE lot = load(dir, "parking.dll", expected_abi, ML_PARKING_IFACE_HASH);
    if (lot == NULL) {
        return 1;
    }
    {
        fee_fn fee = (fee_fn)sym(lot, "mlx_fee");
        stay_fn stay = (stay_fn)sym(lot, "mlx_stay");
        longest_full_fn longest_full = (longest_full_fn)sym(lot, "mlx_longest_full");
        if (fee && stay && longest_full) {
            int32_t v = -7;
            check(fee(30, false, &v) == 0 && v == 0, "`max` keeps the free half hour at 0");
            check(fee(31, false, &v) == 0 && v == 500, "and the minute after it costs");
            check(fee(389, false, &v) == 0 && v == 18000 && fee(1439, false, &v) == 0 &&
                      v == 18000,
                  "`min` holds a day to its limit");
            check(fee(1471, true, &v) == 0 && v == 9250, "a resident pays half");
            check(fee(180000000, true, &v) == 0 && v == 1125000000,
                  "half of a price outside i32 is exact");
            v = -7;
            check(fee(180000000, false, &v) == ML_ST_OVERFLOW && v == -7,
                  "and the whole of it is refused");
            check(fee(-1, true, &v) == ML_PARKING_ERR_E_BAD_TIME && v == -7,
                  "a refusal before any of it arrives as its own code");

            static const struct {
                int32_t minutes;
                const char *text;
            } stays[] = {{0, "0 minutes"}, {1, "1 minute"},  {59, "59 minutes"},
                         {60, "1 hour"},   {119, "1 hour"}, {120, "2 hours"}};
            int all = 1;
            for (size_t i = 0; i < sizeof stays / sizeof stays[0]; i++) {
                char b[16];
                int32_t need = -7;
                all = all && stay(stays[i].minutes, b, (int32_t)sizeof b, &need) == 0 &&
                      strcmp(b, stays[i].text) == 0 && need == (int32_t)strlen(b) + 1;
            }
            check(all, "each branch of `else if` returns its own text");
            int32_t need = -7;
            check(stay(-1, NULL, 0, &need) == ML_PARKING_ERR_E_BAD_TIME && need == -7,
                  "and the branch that fails sets no length");

            const int32_t cars[7] = {9, 10, 12, 4, 10, 10, 11};
            check(longest_full(cars, 7, 10, &v) == 0 && v == 3 &&
                      longest_full(cars, 7, 13, &v) == 0 && v == 0,
                  "`else` starts the count again");
        }
    }
    FreeLibrary(lot);

    /* --- settlement.dll: loops that end on a `break` (SPEC-break) --- */
    HMODULE se = load(dir, "settlement.dll", expected_abi, ML_SETTLEMENT_IFACE_HASH);
    if (se == NULL) {
        return 1;
    }
    {
        settle_fn settle = (settle_fn)sym(se, "mlx_settle");
        covered_fn covered = (covered_fn)sym(se, "mlx_covered");
        if (settle && covered) {
            const int32_t owed[4] = {30, -50, 45, -25};
            const int32_t want[9] = {1, 2, 45, 3, 0, 25, 1, 0, 5};
            int32_t buf[12];
            int32_t need = -7;
            check(settle(owed, 4, buf, 12, &need) == 0 && need == 9 &&
                      memcmp(buf, want, sizeof want) == 0,
                  "`while true` ends when nobody owes anything");
            const int32_t even[2] = {0, 0};
            need = -7;
            check(settle(even, 2, buf, 12, &need) == 0 && need == 0,
                  "and on its first pass when nobody did");
            const int32_t uneven[2] = {5, -4};
            need = -7;
            check(settle(uneven, 2, buf, 12, &need) == ML_SETTLEMENT_ERR_E_BAD_SUM && need == -7,
                  "a refusal before the loop arrives as its own code");

            const int32_t bills[4] = {30, 50, 40, 5};
            int32_t v = -7;
            check(covered(bills, 4, 100, &v) == 0 && v == 2 && covered(bills, 4, 29, &v) == 0 &&
                      v == 0 && covered(bills, 4, 125, &v) == 0 && v == 4,
                  "the first bill that is not covered ends the `for`");
        }
    }
    FreeLibrary(se);

    /* --- route.dll: a list that grew, and a part of one (SPEC-growing-lists) --- */
    HMODULE route = load(dir, "route.dll", expected_abi, ML_ROUTE_IFACE_HASH);
    if (route == NULL) {
        return 1;
    }
    {
        stops_fn stops = (stops_fn)sym(route, "mlx_stops");
        best_items_fn best_items = (best_items_fn)sym(route, "mlx_best_items");
        if (stops && best_items) {
            const int32_t stations[4] = {100, 180, 350, 420};
            const int32_t at[2] = {1, 2};
            int32_t buf[4] = {-1, -1, -1, -1};
            int32_t need = -7;
            check(stops(stations, 4, 500, 200, NULL, 0, &need) == ML_ST_INSUFFICIENT_BUFFER &&
                      need == 2,
                  "a list that grew tells its length first");
            check(stops(stations, 4, 500, 200, buf, 4, &need) == 0 && need == 2 &&
                      memcmp(buf, at, sizeof at) == 0 && buf[2] == -1,
                  "and gives its elements, and no more");
            need = -7;
            check(stops(stations, 4, 200, 200, buf, 4, &need) == 0 && need == 0,
                  "it may have none");
            need = -7;
            check(stops(stations, 4, 500, 90, buf, 4, &need) == ML_ROUTE_ERR_STRANDED &&
                      need == -7,
                  "a refusal while it grows arrives as its own code");

            const int32_t values[4] = {3, 9, -2, 9};
            const int32_t all[4] = {1, 3, 0, 2};
            need = -7;
            check(best_items(values, 4, 2, buf, 4, &need) == 0 && need == 2 &&
                      memcmp(buf, all, 2 * sizeof all[0]) == 0,
                  "the first part of a list is as long as it was cut");
            check(best_items(values, 4, 9, buf, 4, &need) == 0 && need == 4 &&
                      memcmp(buf, all, sizeof all) == 0 &&
                      best_items(values, 4, 0, buf, 4, &need) == 0 && need == 0,
                  "all of it, and none of it, are parts too");
        }
    }
    FreeLibrary(route);

    /* --- vans.dll: two lists out of one computation (SPEC-lists-among-results) --- */
    HMODULE vans = load(dir, "vans.dll", expected_abi, ML_VANS_IFACE_HASH);
    if (vans == NULL) {
        return 1;
    }
    {
        van_of_fn van_of = (van_of_fn)sym(vans, "mlx_van_of");
        van_loads_fn van_loads = (van_loads_fn)sym(vans, "mlx_van_loads");
        page_fn page = (page_fn)sym(vans, "mlx_page");
        if (van_of && van_loads && page) {
            const int32_t weights[5] = {4, 3, 3, 6, 1};
            const int32_t of_each[5] = {0, 0, 1, 2, 1};
            const int32_t carried[3] = {7, 4, 6};
            int32_t buf[6] = {-1, -1, -1, -1, -1, -1};
            int32_t need = -7;
            check(van_loads(weights, 5, 7, NULL, 0, &need) == ML_ST_INSUFFICIENT_BUFFER &&
                      need == 3,
                  "the second list tells its own length first");
            check(van_loads(weights, 5, 7, buf, 6, &need) == 0 && need == 3 &&
                      memcmp(buf, carried, sizeof carried) == 0 && buf[3] == -1,
                  "and gives its elements, and no more");
            check(van_of(weights, 5, 7, buf, 6, &need) == 0 && need == 5 &&
                      memcmp(buf, of_each, sizeof of_each) == 0 && buf[5] == -1,
                  "the first list of the same computation is the other export's");
            need = -7;
            check(van_of(weights, 5, 5, buf, 6, &need) == ML_VANS_ERR_BAD_VALUE && need == -7,
                  "a refusal inside arrives as its own code");

            const int32_t rows[5] = {1, 2, 3, 4, 5};
            need = -7;
            check(page(rows, 5, 2, 2, buf, 6, &need) == 0 && need == 1 && buf[0] == 5,
                  "the last page has what is left");
            need = -7;
            check(page(rows, 5, 3, 2, buf, 6, &need) == 0 && need == 0,
                  "`return [0; 0]` is a page with nothing on it");
        }
    }
    FreeLibrary(vans);

    /* --- shapes.dll: the nine export shapes a wrong adapter gets wrong QUIETLY ---
     *
     * This file already said shapes.mls was "the one that matters most", and then only
     * #included its header. All nine exports were called through hand-written
     * `mem::transmute`s in the Rust oracle - the same belief that wrote the emitter,
     * expressed twice - and by no independent reader at all.
     *
     * The C compiler is that reader: `_Static_assert(_Generic(...))` above binds each pointer
     * type to the HEADER'S OWN declaration, so a shape change stops this file compiling
     * instead of being reproduced in the checker. The values below then exercise the specific
     * wrong adapter each shape exists to catch; the expectations are read off
     * examples/shapes.mls, whose comments name the same traps. */
    HMODULE sh = load(dir, "shapes.dll", expected_abi, ML_SHAPES_IFACE_HASH);
    if (sh == NULL) {
        return 1;
    }
    {
        is_big_fn is_big = (is_big_fn)sym(sh, "mlx_is_big");
        bump_fn bump = (bump_fn)sym(sh, "mlx_bump");
        answer_fn answer = (answer_fn)sym(sh, "mlx_answer");
        pi_ish_fn pi_ish = (pi_ish_fn)sym(sh, "mlx_pi_ish");
        span_fn span = (span_fn)sym(sh, "mlx_span");
        split_fn split = (split_fn)sym(sh, "mlx_split");
        grade_fn grade = (grade_fn)sym(sh, "mlx_grade");
        code_of_fn code_of = (code_of_fn)sym(sh, "mlx_code_of");
        int_to_str_fn tag = (int_to_str_fn)sym(sh, "mlx_tag");

        if (is_big && bump && answer && pi_ish && span && split && grade && code_of && tag) {
            /* `-> bool!`: status and value are different C types, so this one cannot be
               confused by the adapter - it is here because nothing else in the corpus has
               a `bool*` out_value at all. */
            bool big = false;
            check(is_big(200, &big) == 0 && big, "is_big(200) is a true through out_value");
            check(is_big(50, &big) == 0 && !big, "is_big(50) is false, not a failure");
            check(is_big(-1, &big) == ML_SHAPES_ERR_E_NEG, "is_big(-1) reports E_NEG");

            /* THE one (shapes.mls says so): for `-> i32!` the status and the value are both
               int32_t, so `match body(n) { Ok(v) => v, Err(e) => e }` compiles, never writes
               out_value, and reports every non-zero success as an error code. */
            int32_t v = -99;
            check(bump(10, &v) == 0 && v == 3, "bump(10): status 0, value 3 via out_value");
            v = -99;
            check(bump(7, &v) == 0 && v == 0, "bump(7): a success VALUE of 0 is still success");
            v = -99;
            check(bump(8, &v) == 0 && v == ML_SHAPES_ERR_E_NEG,
                  "bump(8): the value equals an error code and the status is still 0");
            v = -99;
            check(bump(-1, &v) == ML_SHAPES_ERR_E_NEG, "bump(-1) reports E_NEG");

            /* Zero parameters AND fallible: the declaration is `(int32_t*)`, not `(void)`. */
            v = -99;
            check(answer(&v) == 0 && v == 42, "answer() takes only its out_value");
            /* Zero parameters and infallible: this one really is `(void)`. */
            check(pi_ish() == 3.5, "pi_ish() is the (void) shape");

            /* Two same-typed outs. rustc cannot catch a swap between them and neither can C -
               only the VALUES can, which is why they are deliberately different. */
            int32_t lo = -99, hi = -99;
            check(span(5, &lo, &hi) == 5, "span returns its input");
            check(lo == 4 && hi == 6, "span writes lo and hi the right way round");

            /* Outs that are not i32, including a bool out. */
            double whole = -99.0;
            bool neg = true;
            check(split(2.25, &whole, &neg) == 0.25, "split returns the fraction");
            check(whole == 2.0 && !neg, "split writes an f64 out and a bool out");
            check(split(-2.25, &whole, &neg) == 0.75 && whole == -3.0 && neg,
                  "split floors toward negative infinity, as <math.h> does");

            /* Fallible WITH a declared out of the same type as the return: the two trailing
               int32_t* slots are exactly what a transposed adapter would swap. */
            int32_t tier = -99;
            v = -99;
            check(grade(3, &tier, &v) == 0, "grade(3) succeeds");
            check(tier == 1 && v == 30, "the declared out comes FIRST, out_value LAST (DP-O1)");
            tier = -99;
            v = -99;
            check(grade(-1, &tier, &v) == ML_SHAPES_ERR_E_NEG, "grade(-1) reports E_NEG");

            /* Fallible taking a string: status + `const char*`. */
            v = -99;
            check(code_of("KR", &v) == 0 && v == 82, "code_of(KR) is 82");
            check(code_of("ODD", &v) == ML_SHAPES_ERR_E_ODD, "code_of(ODD) reports E_ODD");
            v = -99;
            check(code_of("ZZ", &v) == 0 && v == 0, "code_of(ZZ) is a zero VALUE, not a failure");

            /* A Q12 string return whose other parameter is not a string. */
            char b[16];
            int32_t need = -1;
            memset(b, 0, sizeof b);
            check(tag(200, b, (int32_t)sizeof b, &need) == 0 && strcmp(b, "BIG") == 0,
                  "tag(200) builds BIG into the caller's buffer");
            memset(b, 0, sizeof b);
            check(tag(5, b, (int32_t)sizeof b, &need) == 0 && strcmp(b, "SMALL") == 0,
                  "tag(5) builds SMALL");
            check(tag(-1, b, (int32_t)sizeof b, &need) == ML_SHAPES_ERR_E_NEG,
                  "a domain failure beats the buffer protocol");
            /* One byte short of "SMALL" plus its NUL: a failure that writes nothing. */
            unsigned char small_canary[16];
            memset(small_canary, 0xAA, sizeof small_canary);
            need = -1;
            check(tag(5, (char *)small_canary, 5, &need) == ML_ST_INSUFFICIENT_BUFFER,
                  "one byte short is the reserved truncation status");
            check(need == 6, "and needed is exact: SMALL plus the NUL");
            int tag_untouched = 1;
            for (size_t i = 0; i < sizeof small_canary; i++) {
                if (small_canary[i] != 0xAA) {
                    tag_untouched = 0;
                    break;
                }
            }
            check(tag_untouched, "a truncated tag writes not one byte");
        }
    }
    FreeLibrary(sh);

    /* --- the gate must actually REFUSE (SPEC-iface-hash section 3-F) ---
     *
     * argv[3], when present, names a module in `dir` built from a CHANGED pack interface:
     * `boxes(qty, per_box)` became `boxes(per_box, qty)`. That drift is invisible to C -
     * both are `int32_t mlx_boxes(int32_t, int32_t)` - so name resolution succeeds and the
     * call returns a plausible wrong number. Measured: 33 became 0.
     *
     * A gate that is merely present proves nothing (`runtime/ml_abi.h` is this repo's own
     * example of a contract nobody calls), so the refusal is exercised here, and the two
     * checks below say WHY it is the fingerprint doing the work: the symbol still resolves,
     * and the ABI version still matches. */
    /* The block is guarded by argc, and for a slice that guard was silent: without argv[3]
     * the refusal was never exercised and the host still printed GATE_D_OK and exited 0, so
     * a harness that stopped passing the drifted module would have gone on passing (STATUS
     * section 9-A A8). A condition that can skip a check has to say which way it went, and
     * the harness asserts on the marker. (`drift == NULL` was never silent: load_raw counts
     * a failure itself.) */
    if (argc >= 4) {
        HMODULE drift = load_raw(dir, argv[3]);
        if (drift != NULL) {
            check(!gate(drift, argv[3], expected_abi, ML_PACK_IFACE_HASH),
                  "the gate refuses a module whose interface drifted");
            check(GetProcAddress(drift, "mlx_boxes") != NULL,
                  "control: the drifted module still resolves mlx_boxes by name");
            abi_version_fn drift_abi =
                (abi_version_fn)(void *)GetProcAddress(drift, "ml_module_abi_version");
            check(drift_abi != NULL && drift_abi() == (uint32_t)expected_abi,
                  "control: the drifted module still reports the expected abi version");
            FreeLibrary(drift);
            /* Inside the NULL check on purpose: printed one level out, the marker would mean
               "an argument was given", not "the refusal ran" (Grok verify). A module that
               fails to load already counts a failure in load_raw, so GATE_D_OK cannot print
               either way - but a marker that names the wrong thing is how a green run comes
               to mean less than the reader thinks. */
            printf("GATE_D_DRIFT_CHECKED\n");
        }
    } else {
        printf("GATE_D_DRIFT_SKIPPED: no drifted module named on the command line, so the "
               "refusal path was NOT exercised by this run\n");
    }

    /* --- the module-name BOUND, gated rather than argued (SPEC-module-name-length) ---
     *
     * argv[4], when present, names a module in `dir` whose stem is exactly
     * ML_MAX_MODULE_NAME characters - the longest name the compiler will accept. It is
     * passed on the command line rather than added to examples/, because a 64-character
     * example would be dragged into the golden snapshots, the FPC gate and the
     * export-surface measurement, none of which is what is being measured here.
     *
     * What it proves is the half a source-reading guard cannot: that gate()'s derivation
     * actually WORKS at the edge. `doc_claims` checks that the compiler's bound and this
     * file's copy agree; only a run can catch an off-by-one in the strcspn/snprintf pair,
     * where the symbol would be truncated or refused for a module the compiler said was fine.
     *
     * It must PASS the gate, not be refused - that is the whole point.
     *
     * At the same nesting as the drift block above, and with its own marker, for the reason
     * that block records: a condition that can skip a check has to say which way it went. */
    if (argc >= 5) {
        HMODULE longest = load_raw(dir, argv[4]);
        if (longest != NULL) {
            abi_version_fn lv =
                (abi_version_fn)(void *)GetProcAddress(longest, "ml_module_abi_version");
            check(lv != NULL && lv() == (uint32_t)expected_abi,
                  "control: the longest-named module loads and answers");
            /* The pinned value comes from the module itself: this host has no header for a
               module invented at test time, so it asks the module for its own fingerprint
               and gates against THAT. The property under test is that the symbol RESOLVES
               at the bound, not that the value is some number this file knows. */
            char sym[sizeof "ml_iface_hash_" + ML_MAX_MODULE_NAME];
            size_t stem = strcspn(argv[4], ".");
            int n = snprintf(sym, sizeof sym, "ml_iface_hash_%.*s", (int)stem, argv[4]);
            iface_hash_fn lh = NULL;
            if (n > 0 && (size_t)n < sizeof sym) {
                lh = (iface_hash_fn)(void *)GetProcAddress(longest, sym);
            }
            check(lh != NULL,
                  "the fingerprint symbol of a longest-legal-named module resolves");
            check(lh != NULL && gate(longest, argv[4], expected_abi, lh()),
                  "and the gate PASSES it - the compiler's bound fits this host's buffer");
            FreeLibrary(longest);
            printf("GATE_D_NAMEBOUND_CHECKED\n");
        }
    } else {
        printf("GATE_D_NAMEBOUND_SKIPPED: no longest-named module given, so the module name "
               "bound was NOT exercised by this run\n");
    }

    /* --- order.dll: a state machine whose codes come from the HEADER (SPEC-constants E). ---
     *
     * The first version of order.mls wrote its states as zero-argument functions: the header
     * had no name for them, a host had to retype 1..6, and a module that renumbered one passed
     * the gate and was misread (STATUS section 9-67.2). Every code below is a header name. */
    HMODULE ord = load(dir, "order.dll", expected_abi, ML_ORDER_IFACE_HASH);
    if (ord == NULL) {
        return 1;
    }
    next_state_fn next_state = (next_state_fn)sym(ord, "mlx_next_state");
    if (next_state) {
        int32_t state = -7;
        check(next_state(ML_ORDER_CONST_CREATED, ML_ORDER_CONST_PAY, &state) == 0 &&
                  state == ML_ORDER_CONST_PAID,
              "an order paid for is PAID - by the header's names, not retyped numbers");
        state = -7;
        check(next_state(ML_ORDER_CONST_SHIPPED, ML_ORDER_CONST_PAY, &state) ==
                      ML_ORDER_ERR_E_BAD_TRANSITION &&
                  state == -7,
              "an event the state does not accept is a domain error, and writes nothing");
    }
    FreeLibrary(ord);

    /* argv[5], when present, names `order` rebuilt with ONE exported constant renumbered
     * (PAID 2 -> 7) and nothing else. The C signatures are identical and every symbol
     * resolves; before constants this exact change passed the gate silently. The fingerprint
     * now covers the export const table, so the gate must refuse it. Same marker discipline
     * as the drift block above: a condition that can skip a check says which way it went. */
    if (argc >= 6) {
        HMODULE renum = load_raw(dir, argv[5]);
        if (renum != NULL) {
            check(!gate(renum, argv[5], expected_abi, ML_ORDER_IFACE_HASH),
                  "the gate refuses a module whose exported constants were renumbered");
            check(GetProcAddress(renum, "mlx_next_state") != NULL,
                  "control: the renumbered module still resolves mlx_next_state by name");
            FreeLibrary(renum);
            printf("GATE_D_CONSTDRIFT_CHECKED\n");
        }
    } else {
        printf("GATE_D_CONSTDRIFT_SKIPPED: no renumbered module given, so the constant drift "
               "refusal was NOT exercised by this run\n");
    }

    /* --- basket.dll: array INPUT (SPEC-array-input). ---
     *
     * The host's own arrays, borrowed for the call. What a C host adds over the Rust oracle
     * is that the DECLARATION is read by a C compiler: `mlx_basket_total` takes two pointers
     * and two lengths, and the typedef above is bound to the header, so dropping a companion
     * would not compile rather than silently shift every argument. */
    HMODULE bk = load(dir, "basket.dll", expected_abi, ML_BASKET_IFACE_HASH);
    if (bk == NULL) {
        return 1;
    }
    basket_total_fn basket_total = (basket_total_fn)sym(bk, "mlx_basket_total");
    pick_fn pick = (pick_fn)sym(bk, "mlx_pick");
    largest_fn largest = (largest_fn)sym(bk, "mlx_largest");
    how_many_fn how_many = (how_many_fn)sym(bk, "mlx_how_many");
    any_set_fn any_set = (any_set_fn)sym(bk, "mlx_any_set");
    if (basket_total && pick && largest && how_many && any_set) {
        const int32_t qty[3] = {2, 1, 4};
        const int32_t price[3] = {30, 500, 25};
        int32_t got = -1;
        check(basket_total(qty, 3, price, 3, 100, &got) == 0 && got == 260,
              "basket_total reads three lines in ONE call");

        int32_t untouched = 12345;
        check(basket_total(qty, 3, price, 2, 100, &untouched) == ML_BASKET_ERR_E_LENGTH_MISMATCH,
              "mismatched lengths are the module's domain error, not a crash");
        check(untouched == 12345, "and a failed call writes no out-param");

        /* The reserved negative, and the canary that says nothing was written. Only a host
           can choose an out-of-range index -- every loop inside the module is bounded by
           `len`, so this path is unreachable from the .mls source alone. */
        int32_t canary = 0x5A5A5A5A;
        check(pick(qty, 3, 3, &canary) == ML_ST_INDEX_OUT_OF_RANGE,
              "an out-of-range index is the reserved negative status");
        check(canary == 0x5A5A5A5A, "and it leaves the out-param untouched");
        check(pick(qty, 3, -1, &canary) == ML_ST_INDEX_OUT_OF_RANGE,
              "a negative index is out of range too");
        int32_t last = -1;
        check(pick(qty, 3, 2, &last) == 0 && last == 4, "the last element is in range");

        /* A line total with no i32 value. Before SPEC-checked-arithmetic this product wrapped
           to -2, which is <= cap, so the basket answered -2 with status 0. The product now
           lives in basket.mls's helper `line_total`, which has no `!`: this is also the C host's
           evidence that a helper under a `!` caller is checked (SPEC-helper-check-propagation
           acceptance F) -- before that slice the helper would have wrapped silently again. */
        const int32_t big_qty[1] = {INT32_MAX};
        const int32_t two[1] = {2};
        int32_t total = 0x5A5A5A5A;
        check(basket_total(big_qty, 1, two, 1, 100, &total) == ML_ST_OVERFLOW,
              "a line total that overflows is ML_ST_OVERFLOW, not a wrapped number");
        check(total == 0x5A5A5A5A, "and it leaves the out-param untouched");

        double best = 0.0;
        const double xs[3] = {1.5, 9.25, -3.0};
        check(largest(xs, 3, 0.0, &best) == 0 && best == 9.25, "largest over an f64 array");
        best = -1.0;
        check(largest(xs, 0, 42.0, &best) == 0 && best == 42.0,
              "an empty array is an ordinary answer, not an error");

        /* One byte per element on both sides. A module reading four bytes per bool would walk
           past the end of this array and answer from whatever follows it. */
        const bool flags[4] = {false, false, false, true};
        check(how_many(flags, 4) == 4, "len is the number the host passed");
        bool any = false;
        check(any_set(flags, 4, &any) == 0 && any,
              "the fourth bool is set, and it is one byte along");
    }

    /* --- schedule.dll / allocate.dll: array RETURN (SPEC-array-return). ---
     *
     * What a C host adds over the Rust oracle here is the ALLOCATION. The unit trap this
     * slice introduces only exists on this side: ml_cap is the host's promise, and a host
     * that copies the string retry -- malloc(*ml_needed) -- allocates bytes while promising
     * elements. This host does the multiplication the header prescribes, in code, because
     * an example is a stronger instruction than a comment. */
    HMODULE sc = load(dir, "schedule.dll", expected_abi, ML_SCHEDULE_IFACE_HASH);
    if (sc == NULL) {
        return 1;
    }
    schedule_fn schedule = (schedule_fn)sym(sc, "mlx_schedule");
    if (schedule) {
        int32_t buf[16];
        int32_t needed = -999;
        memset(buf, 0xAA, sizeof buf);
        check(schedule(100000, 7, buf, 16, &needed) == 0 && needed == 7,
              "an array return fills the host's buffer and reports 7 ELEMENTS");
        int32_t sum = 0;
        for (int i = 0; i < needed; i++) {
            sum += buf[i];
        }
        check(sum == 99995, "and the elements are the schedule, not zeroes");

        /* Truncation. The whole buffer is compared byte by byte: a partial write of three
           elements would leave the tail intact, and an element-wise check on the tail would
           pass while the protocol was broken. */
        unsigned char canary[3 * sizeof(int32_t)];
        memset(canary, 0xAA, sizeof canary);
        needed = -999;
        check(schedule(100000, 7, (int32_t *)canary, 3, &needed) == ML_ST_INSUFFICIENT_BUFFER,
              "a buffer too small is a FAILURE, not a short success");
        check(needed == 7, "and the host is told the exact number of ELEMENTS it needs");
        int clean = 1;
        for (size_t i = 0; i < sizeof canary; i++) {
            if (canary[i] != 0xAA) {
                clean = 0;
            }
        }
        check(clean, "truncation writes NOT ONE BYTE, even though elements are computed");

        /* The probe, and the allocation the header prescribes. Note the `* sizeof *heap`:
           without it this is the eight-times overrun the unit choice makes possible. */
        needed = -999;
        check(schedule(100000, 7, NULL, 0, &needed) == ML_ST_INSUFFICIENT_BUFFER && needed == 7,
              "a probe passes NULL with ml_cap 0 and learns the size");
        int32_t *heap = malloc((size_t)needed * sizeof *heap);
        if (heap) {
            int32_t again = -999;
            check(schedule(100000, 7, heap, needed, &again) == 0 && again == 7,
                  "and the second call always fits -- the probe converges in TWO calls");
            free(heap);
        }

        needed = -999;
        check(schedule(100000, 7, buf, 7, &needed) == 0, "an exact fit is a success");
        needed = -999;
        check(schedule(100000, 7, buf, -5, &needed) == ML_ST_INSUFFICIENT_BUFFER,
              "a negative capacity is zero, not an enormous unsigned one");
    }

    /* SPEC-wide-intermediates acceptance F. one_payment is
       principal * (month + 1) / months - principal * month / months: at 1,000,000,000 over
       12 months, principal * (month + 1) leaves int32_t from month 2 on while every payment
       fits. Checked at each operator that was ML_ST_OVERFLOW; the expression is pure, so the
       module now computes it exactly and narrows once -- the host gets the payment. */
    one_payment_fn one_payment = (one_payment_fn)sym(sc, "mlx_one_payment");
    if (one_payment) {
        int32_t pay = -999;
        check(one_payment(1000000000, 12, 2, &pay) == 0 && pay == 83333334,
              "one_payment(1e9, 12, 2) is 250000000 - 166666666 although 3e9 has no int32_t");
        int32_t total = 0;
        int answered = 1;
        for (int32_t m = 0; m < 12; m++) {
            pay = -999;
            if (one_payment(1000000000, 12, m, &pay) != 0) {
                answered = 0;
            } else {
                total += pay;
            }
        }
        check(answered && total == 1000000000,
              "every month answers and the twelve payments sum to the principal exactly");
        /* The domain check comes first and still owns its status. */
        pay = -999;
        check(one_payment(1000000000, 12, 12, &pay) == ML_SCHEDULE_ERR_E_BAD_TERM && pay == -999,
              "month 12 of 12 is the domain error and leaves the out-param untouched");
    }

    HMODULE al = load(dir, "allocate.dll", expected_abi, ML_ALLOCATE_IFACE_HASH);
    if (al == NULL) {
        return 1;
    }
    allocate_fn allocate = (allocate_fn)sym(al, "mlx_allocate");
    in_stock_fn in_stock = (in_stock_fn)sym(al, "mlx_in_stock");
    if (allocate && in_stock) {
        /* The rule this slice was opened for. Warehouse w depends on what the earlier ones
           took, so before array return the host called once per warehouse and the module
           re-walked the prefix every time. One call now. */
        const int32_t stock[3] = {10, 20, 5};
        int32_t got[3];
        int32_t needed = -999;
        memset(got, 0xAA, sizeof got);
        check(allocate(stock, 3, 25, got, 3, &needed) == 0 && needed == 3,
              "the sequential rule answers in ONE call");
        check(got[0] == 10 && got[1] == 15 && got[2] == 0,
              "and it fills the warehouses in order until the order is met");

        /* An element the module never assigned is ZERO, not the host's leftover bytes. */
        needed = -999;
        memset(got, 0xAA, sizeof got);
        check(allocate(stock, 3, 10, got, 3, &needed) == 0, "a smaller order succeeds");
        check(got[0] == 10 && got[1] == 0 && got[2] == 0,
              "and the warehouses it never reached read as 0, not as 0xAAAAAAAA");

        /* One byte per element on the way OUT, which is the direction array input could not
           test. A host declaring four-byte booleans would read a stride that is not there. */
        unsigned char raw[8];
        memset(raw, 0xAA, sizeof raw);
        needed = -999;
        check(in_stock(stock, 3, (bool *)raw, 8, &needed) == 0 && needed == 3,
              "a [bool] result reports its element count");
        check(raw[0] == 1 && raw[1] == 1 && raw[2] == 1,
              "one byte per element, in order");
        check(raw[3] == 0xAA, "and it does not write past the elements it declared");
    }

    /* --- picking.dll: lists inside the module, and functions that return them ---
     * (SPEC-module-lists). The module takes memory for its lists and gives all of it back
     * before the call ends; this host allocates what it receives, as for allocate.dll. */
    HMODULE pi = load(dir, "picking.dll", expected_abi, ML_PICKING_IFACE_HASH);
    if (pi == NULL) {
        return 1;
    }
    picked_fn picked = (picked_fn)sym(pi, "mlx_picked");
    stock_left_fn stock_left = (stock_left_fn)sym(pi, "mlx_stock_left");
    if (picked && stock_left) {
        const int32_t stock[2] = {5, 3};
        const int32_t items[4] = {0, 0, 1, 0};
        const int32_t wanted[4] = {4, 3, 3, 1};
        const int32_t urgency[4] = {1, 9, 5, 2};
        /* The second order goes first and takes 3 of 5; the last takes 1; the first wants 4
           of the 1 that is left. */
        unsigned char raw[6];
        int32_t needed = -999;
        memset(raw, 0xAA, sizeof raw);
        check(picked(stock, 2, items, 4, wanted, 4, urgency, 4, (bool *)raw, 6, &needed) == 0 &&
                  needed == 4,
              "picked answers for four orders in ONE call");
        check(raw[0] == 0 && raw[1] == 1 && raw[2] == 1 && raw[3] == 1 && raw[4] == 0xAA,
              "the most urgent orders are filled first, one byte per element");

        needed = -999;
        check(stock_left(stock, 2, items, 4, wanted, 4, urgency, 4, NULL, 0, &needed) ==
                      ML_ST_INSUFFICIENT_BUFFER &&
                  needed == 2,
              "a list the module made is probed like any array return");
        int32_t left[2] = {-7, -7};
        check(stock_left(stock, 2, items, 4, wanted, 4, urgency, 4, left, 1, &needed) ==
                      ML_ST_INSUFFICIENT_BUFFER &&
                  left[0] == -7 && left[1] == -7,
              "and one that does not fit writes nothing");
        check(stock_left(stock, 2, items, 4, wanted, 4, urgency, 4, left, 2, &needed) == 0 &&
                  needed == 2 && left[0] == 1 && left[1] == 0,
              "stock_left answers from what `picked` decided");
        check(stock[0] == 5 && stock[1] == 3, "and the host's own array is as it was");

        needed = -999;
        check(picked(stock, 2, items, 4, wanted, 3, urgency, 4, (bool *)raw, 6, &needed) ==
                      ML_PICKING_ERR_E_LENGTHS &&
                  needed == -999,
              "a failure three calls down arrives as its own code, and nothing is written");
    }


    if (failures == 0) {
        printf("GATE_D_OK\n");
        return 0;
    }
    printf("GATE_D_FAILED (%d)\n", failures);
    return 1;
}
