#!/usr/bin/env bash
# Can another app put a card into AnkiDroid on an Android TV? Leaves pictures and what was said in `out`.
mkdir -p out; exec > >(tee out/log.txt) 2>&1
source tests/android/emulator.sh
set -x
adb shell pm list features | grep -iE "touch|leanback"
gh release download v2.25.3 -R ankidroid/Anki-Android -p 'variant-abi-AnkiDroid-*-x86.apk' -D /tmp/anki
adb install -g /tmp/anki/*.apk
shot() { adb exec-out screencap -p > "out/$1.png"; }
U=content://com.ichi2.anki.flashcards
echo "== before its first start"; adb shell content query --uri $U/models 2>&1 | cut -c1-300 | head -4
adb shell monkey -p com.ichi2.anki 1; sleep 15; shot first
adb shell input keyevent KEYCODE_DPAD_CENTER; sleep 6; shot second
adb shell dumpsys activity activities | grep -m3 -i "resumed"
echo "== after it"; adb shell content query --uri $U/models 2>&1 | cut -c1-400 | head -6
adb shell content query --uri $U/decks 2>&1 | cut -c1-300 | head -4
M=$(adb shell content query --uri $U/models --projection _id:name:num_cards 2>/dev/null | grep -m1 -oE "_id=[0-9]+" | cut -d= -f2)
printf 'content insert --uri %s/notes --bind mid:l:%s --bind flds:s:"食べる\x1fto eat" --bind tags:s:nuvigo\n' "$U" "$M" > /tmp/add.sh
adb push /tmp/add.sh /data/local/tmp/add.sh; adb shell sh /data/local/tmp/add.sh
echo "== notes"; adb shell "content query --uri $U/notes --projection _id:flds:tags" 2>&1 | cut -c1-300 | head
adb shell am force-stop com.ichi2.anki; adb shell monkey -p com.ichi2.anki 1; sleep 8; shot third
adb emu kill
