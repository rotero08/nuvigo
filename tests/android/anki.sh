#!/usr/bin/env bash
# Can another app put a card into AnkiDroid on an Android TV? Leaves pictures and what was said in `out`.
set -x
mkdir -p out; exec > >(tee out/log.txt) 2>&1
echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm.rules
sudo udevadm control --reload-rules; sudo udevadm trigger --name-match=kvm
B=$ANDROID_HOME/cmdline-tools/latest/bin; I="system-images;android-34;android-tv;x86"
yes | "$B/sdkmanager" emulator platform-tools "$I" | tail -3
export ANDROID_AVD_HOME=$HOME/avd; mkdir -p "$ANDROID_AVD_HOME"
export PATH=$PATH:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator
echo no | "$B/avdmanager" create avd -n tv -k "$I" -d tv_1080p --force
emulator -list-avds | grep -qx tv || { echo "there is no virtual TV"; exit 1; }
emulator -avd tv -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect > out/emulator.txt 2>&1 &
timeout 120 adb wait-for-device || { echo "the TV does not start"; exit 1; }
timeout 300 bash -c 'until [ "$(adb shell getprop sys.boot_completed | tr -d "\r")" = 1 ]; do sleep 2; done'
adb root; sleep 3; timeout 60 adb wait-for-device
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
