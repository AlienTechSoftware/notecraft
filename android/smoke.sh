#!/usr/bin/env bash
# Installs the APK android/build.sh wrote on a running emulator or phone and exercises it
# (issue #676): launch, the first-use wizard, the Welcome notebook, typing into a page,
# saving and reopening, and switching between Type and Draw. It finds what it taps through
# the accessibility tree NoteCraft gives TalkBack, so it does not depend on the screen size.
#
#   bash android/smoke.sh                  # the APK for the device's own ABI, from dist/android
#   bash android/smoke.sh path/to/app.apk  # a given APK
#
# An x86_64 emulator runs the arm64 APK through ARM translation, where NoteCraft offers no
# accessibility tree (NoteCraftActivity.getAccessibilityHost). There the check stops after
# launch: it installs, starts, and checks the window opened without a crash. Build the x86_64
# APK (NOTECRAFT_ANDROID_ABI=x86_64 bash android/build.sh) to exercise the editor on one.
#
# Needs adb on PATH (or under ANDROID_HOME) and python3. It uninstalls NoteCraft first, which
# deletes NoteCraft's own storage on the device: run it on a test device or emulator only.
# The results, with the build and the device, go to dist/android/smoke-report.txt (or
# SMOKE_REPORT).
set -Eeuo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
command -v adb >/dev/null || PATH="$SDK/platform-tools:$PATH"
VERSION="$(tr -d '\r' < "$ROOT/Cargo.toml" | sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\([^"]*\)"$/\1/p' | head -n 1)"
DIST="${DIST:-$ROOT/dist/android}"
PACKAGE=com.alientechsoftware.notecraft
REPORT="${SMOKE_REPORT:-$DIST/smoke-report.txt}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

adb wait-for-device
abi="$(adb shell getprop ro.product.cpu.abi | tr -d '\r')"
case "$abi" in
    x86_64) arch=x86_64 ;;
    arm64-v8a) arch=arm64 ;;
    *) echo "unsupported device ABI: $abi" >&2; exit 1 ;;
esac
APK="${1:-$DIST/notecraft-$VERSION-android-$arch.apk}"
[[ -s "$APK" ]] || { echo "missing package: $APK" >&2; exit 1; }
translated=false
[[ "$abi" == x86_64 && "$APK" == *arm64* ]] && translated=true

mkdir -p "$DIST"
{
    echo "NoteCraft Android smoke check"
    echo "APK: $(basename "$APK") ($(sha256sum "$APK" | cut -c1-16))"
    echo "Device: $(adb shell getprop ro.product.model | tr -d '\r'), Android $(adb shell getprop ro.build.version.release | tr -d '\r') (API $(adb shell getprop ro.build.version.sdk | tr -d '\r')), $abi"
    [[ "$translated" == true ]] && echo "The arm64 APK runs through ARM translation: launch only."
} > "$REPORT"

pass() { echo "PASS $*" | tee -a "$REPORT"; }
# Keep the startup messages even when emulator services fill the last few hundred lines.
save_logcat() {
    adb logcat -b main -b system -b crash -d -v threadtime -s \
        'NoteCraft:V' 'AndroidRuntime:E' 'NativeActivity:V' 'ActivityTaskManager:I' \
        'WindowManager:W' 'DEBUG:F' 'libc:F' 'libEGL:W' 'EGL_emulation:W' \
        > "$1" 2>&1 || true
}
fail() {
    echo "FAIL $*" | tee -a "$REPORT"
    save_logcat "$DIST/smoke-logcat.txt"
    adb exec-out screencap -p > "$DIST/smoke-failure.png" 2>/dev/null || true
    # The last successful tree is diagnostic only; assertions always use a fresh dump.
    if [[ -s "$WORK/ui.xml" ]]; then
        cp "$WORK/ui.xml" "$DIST/smoke-ui.txt"
    elif [[ -s "$WORK/last-ui.xml" ]]; then
        cp "$WORK/last-ui.xml" "$DIST/smoke-last-ui.txt"
    fi
    if [[ -s "$WORK/last-dump-error.log" ]]; then
        cp "$WORK/last-dump-error.log" "$DIST/smoke-ui-dump.txt"
    fi
    echo "The log is in $DIST/smoke-logcat.txt and the screen in $DIST/smoke-failure.png." >&2
    exit 1
}

# Fails when NoteCraft is not running or crashed since the log was cleared.
alive() {
    local crash
    crash="$(adb logcat -b crash -d 2>/dev/null || true)"
    if grep -Fq -e "Process: $PACKAGE, PID:" -e ">>> $PACKAGE <<<" <<< "$crash"; then
        fail "$1: NoteCraft crashed"
    fi
    [[ -n "$(adb shell pidof "$PACKAGE" | tr -d '\r')" ]] || fail "$1: NoteCraft is not running"
}

# Waits up to 90 seconds for the ready marker, failing immediately if the native activity
# reports an error. Returns 1 when the window has not opened by then.
wait_for_window() {
    local i logs stage="$1"
    for ((i = 0; i < 90; i++)); do
        if logs="$(adb logcat -d -s NoteCraft:I)"; then
            if grep -Fq -e "NoteCraft stopped:" -e "NoteCraft could not start:" <<< "$logs"; then
                fail "$stage: NoteCraft reported a startup error"
            fi
            if grep -Fq "window ready" <<< "$logs"; then
                return 0
            fi
        fi
        sleep 1
    done
    return 1
}

# Keeps what a hung start leaves behind: NoteCraft's log and, where the device allows it, the
# native stack of each of its threads (smoke-hang-*.txt, uploaded with the report).
HANGS=0
apk_id="$(basename -- "$APK" .apk)"
apk_id="${apk_id//[^a-zA-Z0-9._-]/_}"
# Both APKs use the same emulator and artifact directory, and local runs can reuse them.
HANG_PREFIX="smoke-hang-$arch-${apk_id:0:80}-${WORK##*.}"
keep_hang() {
    local pid pids prefix
    HANGS=$((HANGS + 1))
    prefix="$DIST/$HANG_PREFIX-$HANGS"
    save_logcat "$prefix-logcat.txt"
    pids="$(adb shell pidof "$PACKAGE" 2>/dev/null | tr -d '\r' || true)"
    read -r pid _ <<< "$pids"
    if [[ "$pid" =~ ^[0-9]+$ ]]; then
        # The emulator's google_apis image has su; a phone without it may refuse the dump.
        adb shell "su 0 debuggerd -b $pid" > "$prefix-stacks.txt" 2>&1 ||
            adb shell "debuggerd -b $pid" > "$prefix-stacks.txt" 2>&1 || true
    else
        echo "NoteCraft was not running" > "$prefix-stacks.txt"
    fi
}

# Starts NoteCraft and waits for its window. On the CI emulator's software Vulkan device the
# start sometimes hangs after NoteCraft picks Vulkan, before the window opens (2 of the 5
# nightlies after the renderer fix of 2026-12-04). Keep the hang's log and stacks, then try
# once more from a cold start; a second hang fails the check.
open_window() {
    local stage="$1"
    adb logcat -c
    start_activity "$stage"
    wait_for_window "$stage" && return 0
    keep_hang
    adb shell am force-stop "$PACKAGE"
    adb logcat -c
    start_activity "$stage, second try"
    if ! wait_for_window "$stage, second try"; then
        keep_hang
        fail "$stage: the window did not open within 90 seconds, twice"
    fi
    local note="$stage: the first start hung for 90 seconds; the second opened (log and stacks in $HANG_PREFIX-$HANGS-*.txt)"
    echo "WARN $note" | tee -a "$REPORT"
    if [[ -n "${GITHUB_ACTIONS:-}" ]]; then echo "::warning title=Android smoke ($arch)::$note"; fi
}

# Preserve Activity Manager's startup result. It can report an error or wait timeout
# even when adb itself returns zero; neither is a substitute for the app's ready marker.
start_activity() {
    local stage="$1" outcome
    if ! outcome="$(adb shell am start -W -n "$PACKAGE/.NoteCraftActivity" 2>&1)"; then
        printf '%s\n' "$outcome" | tee -a "$REPORT"
        fail "$stage: Activity Manager could not start NoteCraft"
    fi
    printf '%s\n' "$outcome" | tee -a "$REPORT"
    if grep -qE '^(Error|Exception)(:| )' <<< "$outcome"; then
        fail "$stage: Activity Manager reported an error"
    fi
}

# The accessibility tree, as uiautomator reads it, in $WORK/ui.xml.
dump() {
    # A failed dump must not let the previous screen satisfy the next assertion.
    if adb shell 'rm -f /sdcard/notecraft-ui.xml && uiautomator dump /sdcard/notecraft-ui.xml' > "$WORK/dump.log" 2>&1 &&
        adb pull /sdcard/notecraft-ui.xml "$WORK/ui.xml" >> "$WORK/dump.log" 2>&1 &&
        [[ -s "$WORK/ui.xml" ]]; then
        cp "$WORK/ui.xml" "$WORK/last-ui.xml"
    else
        : > "$WORK/ui.xml"
        # Keep the newest failed sample even if a later dump succeeds but lacks the field.
        { echo "Accessibility dump failed or returned an empty tree."; cat "$WORK/dump.log"; } > "$WORK/last-dump-error.log"
    fi
}

# Prints "x y" for the centre of the first node whose text or description is $1 (exactly, or
# starting with it when $2 is "prefix"), or nothing. An optional $3 restricts the node
# to an editable field with this label and checks its actual text instead.
# With focused-text mode, report that visible, focused field value (including empty).
find_node() {
    python3 - "$WORK/ui.xml" "$1" "${2:-exact}" "${3:-}" <<'PY'
import re, sys
import xml.etree.ElementTree as ET
try:
    root = ET.parse(sys.argv[1]).getroot()
except Exception:
    sys.exit(0)
want, mode, field = sys.argv[2:]
for node in root.iter("node"):
    if field and (node.get("class") != "android.widget.EditText"
                  or node.get("content-desc") != field):
        continue
    labels = (node.get("text", ""),) if field else (node.get("content-desc", ""), node.get("text", ""))
    if mode == "focused-text":
        matches = field and node.get("focused") == "true"
    else:
        matches = any(label == want or (mode == "prefix" and label.startswith(want)) for label in labels)
    if not matches:
        continue
    bounds = list(map(int, re.findall(r"\d+", node.get("bounds", ""))))
    if len(bounds) != 4:
        continue
    x1, y1, x2, y2 = bounds
    if x2 > x1 and y2 > y1:
        if mode == "focused-text":
            print("text=" + labels[0])
        else:
            print((x1 + x2) // 2, (y1 + y2) // 2)
        sys.exit(0)
PY
}

# Poll for a node using fresh dumps; never reuse the previous screen after a failed dump.
wait_for_node() {
    local i at
    for ((i = 0; i < 10; i++)); do
        dump
        at="$(find_node "$@")"
        if [[ -n "$at" ]]; then
            printf '%s\n' "$at"
            return 0
        fi
        sleep 2
    done
    return 1
}

# Tap once, only after the requested node appears.
tap() {
    local at
    at="$(wait_for_node "$@")" || fail "no \"$1\" on screen"
    # shellcheck disable=SC2086
    adb shell input tap $at
    sleep 1
}

# Succeeds when a node named $1 is on screen.
shown() {
    dump
    [[ -n "$(find_node "$1" "${2:-exact}")" ]]
}

wait_for_title() {
    local i words="$1" committed="$2"
    for ((i = 0; i < 5; i++)); do
        dump
        if python3 - "$WORK/ui.xml" "$words" "$committed" <<'PY'
import sys
import xml.etree.ElementTree as ET
path, words, committed = sys.argv[1:]
try:
    root = ET.parse(path).getroot()
except (ET.ParseError, OSError):
    sys.exit(1)
sys.exit(not any(
    node.get("content-desc") == "Title"
    and words in node.get("text", "")
    and (committed == "false" or node.get("focused") == "false")
    for node in root.iter("node")
))
PY
        then
            return 0
        fi
        sleep 2
    done
    return 1
}

adb uninstall "$PACKAGE" >/dev/null 2>&1 || true
adb install -r "$APK" >/dev/null || fail "install"
pass "install"
open_window "launch"
sleep 3
alive "launch"
pass "launch: the window opened"

if [[ "$translated" == true ]]; then
    echo "Launch only: the editor checks need an APK for the device's own ABI." | tee -a "$REPORT"
    exit 0
fi

# The first-use wizard: privacy, the notebooks folder, the page format, the Welcome notebook,
# then Finish. The choices stay as offered.
for step in Next Next Next Next Finish; do
    tap "$step"
    sleep 1
done
# Installing and opening Welcome can outlast the first accessibility dump after Finish.
# Keep the same assertion, but wait for the real Welcome page to appear.
wait_for_node "Welcome to NoteCraft" prefix >/dev/null || fail "the Welcome notebook did not open"
alive "wizard"
pass "wizard: finished"
pass "the Welcome notebook opened"

# Insert > File Printout of a two-page PDF onto the Welcome page (issue #988). Rendering the
# pages needs a temporary folder the app can write; Android's default for Rust,
# /data/local/tmp, is not one, and the printout then fails with "permission denied".
# A ribbon button's label is two lines ("File" and "Printout"); compare it with its line
# breaks as spaces. Prints "x y" for the first such node on screen, or nothing.
find_ribbon() {
    python3 - "$WORK/ui.xml" "$1" <<'PY'
import re, sys
import xml.etree.ElementTree as ET
try:
    root = ET.parse(sys.argv[1]).getroot()
except Exception:
    sys.exit(0)
for node in root.iter("node"):
    labels = (node.get("content-desc", ""), node.get("text", ""))
    if not any(" ".join(label.split()) == sys.argv[2] for label in labels):
        continue
    bounds = list(map(int, re.findall(r"\d+", node.get("bounds", ""))))
    if len(bounds) == 4 and bounds[2] > bounds[0] and bounds[3] > bounds[1]:
        print((bounds[0] + bounds[2]) // 2, (bounds[1] + bounds[3]) // 2)
        sys.exit(0)
PY
}
# The ribbon opens a moment after its tab is tapped, and may be wider than the screen: wait
# for its first button, then swipe the row left until the wanted button shows.
tap_ribbon() {
    local label="$1" row="$2" i at y width
    width="$(adb shell wm size | tr -d '\r' | sed -n 's/^Physical size: \([0-9]*\)x.*/\1/p' | tail -n 1)"
    [[ "$width" =~ ^[0-9]+$ ]] || fail "printout: cannot read the screen width"
    for ((i = 0; i < 10; i++)); do
        dump
        at="$(find_ribbon "$label")"
        if [[ -n "$at" ]]; then
            # shellcheck disable=SC2086
            adb shell input tap $at
            sleep 1
            return 0
        fi
        at="$(find_ribbon "$row")"
        if [[ -n "$at" ]]; then
            y="${at#* }"
            adb shell input swipe $((width * 85 / 100)) "$y" $((width * 15 / 100)) "$y" 300
        fi
        sleep 2
    done
    fail "printout: no \"$label\" in the ribbon"
}
PDF="notecraft-smoke.pdf"
NOTEBOOKS="/sdcard/Android/data/$PACKAGE/files/NoteCraft"
python3 - "$WORK/$PDF" <<'PY'
import sys
pages = [(0.9, 0.2, 0.2), (0.2, 0.4, 0.9)]
objects = ["<< /Type /Catalog /Pages 2 0 R >>",
           "<< /Type /Pages /Kids [%s] /Count %d >>" % (" ".join("%d 0 R" % (3 + 2 * i) for i in range(len(pages))), len(pages))]
for i, (r, g, b) in enumerate(pages):
    content = "%s %s %s rg 0 0 200 200 re f" % (r, g, b)
    objects.append("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents %d 0 R >>" % (4 + 2 * i))
    objects.append("<< /Length %d >>\nstream\n%s\nendstream" % (len(content), content))
pdf, offsets = b"%PDF-1.4\n", []
for n, body in enumerate(objects, 1):
    offsets.append(len(pdf))
    pdf += b"%d 0 obj\n%s\nendobj\n" % (n, body.encode())
xref = len(pdf)
pdf += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
pdf += b"".join(b"%010d 00000 n \n" % o for o in offsets)
pdf += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objects) + 1, xref)
open(sys.argv[1], "wb").write(pdf)
PY
adb push "$WORK/$PDF" "$NOTEBOOKS/$PDF" >/dev/null || fail "printout: could not copy the PDF into NoteCraft's folder"
tap "Insert"
tap_ribbon "File Printout" "Insert Space"
# Without All files access the browser opens on the notebooks folder, where the PDF is.
tap "$PDF"
assets="$NOTEBOOKS/welcome-to-notecraft/00-start/welcome/assets"
printed=""
for ((i = 0; i < 30; i++)); do
    if adb shell ls "$assets" 2>/dev/null | tr -d '\r' | grep -Fqx "$PDF.printout-002.png"; then
        printed=yes
        break
    fi
    dump
    if grep -Fq "printout workspace" "$WORK/ui.xml"; then
        status="$(python3 -c 'import sys, xml.etree.ElementTree as ET
for n in ET.parse(sys.argv[1]).getroot().iter("node"):
    for label in (n.get("text", ""), n.get("content-desc", "")):
        if "printout workspace" in label:
            print(label); sys.exit()' "$WORK/ui.xml")"
        fail "printout: NoteCraft reported \"$status\""
    fi
    sleep 2
done
[[ -n "$printed" ]] || fail "printout: no printout pages of $PDF in the page's assets after 60 seconds"
adb shell ls "$assets" | tr -d '\r' | grep -Fqx "$PDF" || fail "printout: $PDF is not attached to the page"
alive "printout"
pass "printout: both pages of a PDF were inserted on the page, with the PDF attached"

# The fresh wizard installs Welcome under the app's external files directory.
# Inspect only that fixture. On devices where adb cannot read app storage the UI
# assertion still runs and the report explicitly distinguishes unavailable evidence.
check_saved_title() {
    local stage="$1" page="/sdcard/Android/data/$PACKAGE/files/NoteCraft/welcome-to-notecraft/00-start/welcome" ext
    for ext in html md; do
        if adb exec-out cat "$page/index.$ext" > "$WORK/page" 2>/dev/null && [[ -s "$WORK/page" ]]; then
            if grep -qE '^(<title>|title: )' "$WORK/page"; then
                grep -E '^(<title>|title: )' "$WORK/page" | grep -F "$WORDS" >/dev/null ||
                    fail "$stage: the typed words are missing from the saved title in index.$ext"
                pass "$stage: Welcome title on disk in index.$ext"
                return
            fi
        fi
    done
    echo "WARN $stage: no readable Welcome title metadata. Only the UI check is available." | tee -a "$REPORT"
}

# Type into the page title and check it is saved: reopen NoteCraft and look for the words.
WORDS="smoke check"
tap "Title"
adb shell input keyevent KEYCODE_MOVE_END
adb shell input text "%s${WORDS// /%s}"
wait_for_title "$WORDS" false || fail "typing: the title does not show \"$WORDS\""
pass "typing: the title shows the typed words"
# Enter finishes editing the title and saves it before Android stops the app.
adb shell input keyevent KEYCODE_ENTER
wait_for_title "$WORDS" true || fail "saving: Enter did not finish editing the title"
check_saved_title "before Home"
adb shell input keyevent KEYCODE_HOME
sleep 4
adb shell am force-stop "$PACKAGE"
check_saved_title "after force-stop"
open_window "relaunch"
sleep 4
alive "relaunch"
wait_for_title "$WORDS" true || fail "reopen: the active title does not show the typed words"
pass "reopen: the typed words were saved"

# Suspend a second edit without Enter or a wait for autosave. The suffix must
# survive both the activity transition and a new process.
tap "Title"
adb shell input keyevent KEYCODE_MOVE_END
WORDS="${WORDS}7"
adb shell 'input text 7 && input keyevent KEYCODE_HOME'
sleep 4
adb shell am force-stop "$PACKAGE"
check_saved_title "suspended edit"
open_window "relaunch after suspended edit"
wait_for_title "$WORDS" true || fail "the last character before Home was lost"
pass "suspend: title edit saved without Enter"

# Draw and Type.
tap "Draw"
alive "Draw tab"
shown "Draw" || fail "the Draw tab is gone"
tap "Home"
alive "Home tab"
pass "Draw and Home tabs switch"

# The emulator can drop even paced synthetic keystrokes. Confirm each prefix in the
# focused EditText, and retry a key only after two fresh readings of the old value.
type_format() {
    local label="$1" value="$2" i sample actual previous next unchanged
    tap "" exact "$label"
    dump
    [[ "$(find_node "" focused-text "$label")" == "text=" ]] ||
        fail "date/time: $label was not focused and empty"
    for ((i = 0; i < ${#value}; i++)); do
        previous="text=${value:0:i}"
        next="text=${value:0:i+1}"
        unchanged=0
        adb shell input text "${value:i:1}"
        for ((sample = 0; sample < 6; sample++)); do
            dump
            actual="$(find_node "" focused-text "$label")"
            if [[ "$actual" == "$next" ]]; then
                break
            elif [[ "$actual" == "$previous" ]]; then
                unchanged=$((unchanged + 1))
                if [[ "$unchanged" == 2 && "$sample" -lt 5 ]]; then
                    adb shell input text "${value:i:1}"
                    unchanged=0
                fi
            elif [[ -n "$actual" ]]; then
                fail "date/time: $label received unexpected text at character $((i+1))"
            else
                # No fresh focused field: don't infer a dropped key or send more input.
                unchanged=0
            fi
        done
        if [[ "$actual" != "$next" ]]; then
            if [[ ! -s "$WORK/ui.xml" ]]; then
                fail "date/time: no fresh accessibility tree for $label at character $((i+1))"
            elif [[ -z "$actual" ]]; then
                fail "date/time: $label was not visible and focused at character $((i+1))"
            fi
            fail "date/time: $label did not accept character $((i+1))"
        fi
    done
}

# File > Options saves the formats as a pair. A fixed preview makes this independent of
# the emulator's date, clock, and time zone.
tap "File"
tap "Options"
tap "Date and time formats"
date_format='%Y/%m/%d'
time_format='%H.%M'
type_format "Date format" "$date_format"
type_format "Time format" "$time_format"
if adb shell dumpsys input_method | grep 'mInputShown=true' >/dev/null; then
    adb shell input keyevent KEYCODE_BACK
fi
wait_for_node "$date_format" exact "Date format" >/dev/null || fail "date/time: the Date format field did not receive the expected text"
wait_for_node "$time_format" exact "Time format" >/dev/null || fail "date/time: the Time format field did not receive the expected text"
wait_for_node "2001/02/03, 17.08" >/dev/null || fail "date/time: the preview did not use both formats"
tap "Save formats"
adb shell am force-stop "$PACKAGE"
open_window "relaunch to verify formats"
tap "File"
tap "Options"
tap "Date and time formats"
wait_for_node "2001/02/03, 17.08" >/dev/null || fail "date/time: the formats did not persist after restart"
pass "date/time: custom formats previewed, saved, and persisted after restart"

echo "All checks passed." | tee -a "$REPORT"
