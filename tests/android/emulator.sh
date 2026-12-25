# Starts a virtual Android TV, or the device that $IMAGE and $DEVICE name, and leaves `adb` ready for it. To be sourced; needs $ANDROID_HOME, as on GitHub's Linux.
mkdir -p out "$HOME/.android" "$HOME/avd"
export ANDROID_AVD_HOME=$HOME/avd PATH=$PATH:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator
echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm.rules > /dev/null
sudo udevadm control --reload-rules; sudo udevadm trigger --name-match=kvm
image=${IMAGE:-system-images;android-34;android-tv;x86}
yes | "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" emulator platform-tools "$image" > out/sdk.txt 2>&1
echo no | "$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager" create avd -n tv -k "$image" -d "${DEVICE:-tv_1080p}" --force > /dev/null
adb start-server # makes the key that the emulator lets in, which has to be there before it starts
emulator -avd tv -no-window -no-audio -no-boot-anim -no-snapshot -no-metrics -gpu swiftshader_indirect -memory 3072 > out/emulator.txt 2>&1 &
timeout 300 bash -c 'until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d "\r")" = 1 ]; do sleep 2; done' || { echo "it does not start"; adb devices; exit 1; }
# A new device restarts Google's services once or twice soon after the start, and Android then ends every app that has a font
# from them, as Nuvio does. So this waits until they have been the same for 40 seconds, or for three minutes.
same=0; was=
for _ in $(seq 36); do
  now=$(adb shell pidof com.google.android.gms.persistent | tr -d '\r' || true)
  if [ -n "$now" ] && [ "$now" = "$was" ]; then same=$((same + 1)); else same=0; fi
  [ "$same" -lt 8 ] || break
  was=$now; sleep 5
done
