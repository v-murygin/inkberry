#!/bin/sh
# Tries install.sh on a system that it may damage. tools/installer runs it in a container.
#
# The container lacks pins, a running systemd and Inkberry's releases. For these there are
# stand-ins; everything else is real: users, files, checksums, archives, full and read-only disks.
# curl is the real one too, but finds the release in a folder.
set -eu

if [ ! -e /.dockerenv ]; then
  echo "This changes the system that it runs on. Use tools/installer." >&2
  exit 2
fi

source=/src
install=$source/packaging/install.sh
address=$(sed -n 's/^ADDRESS=//p' "$install")/releases/latest/download
release=/release
boot=/boot/firmware/config.txt
lib=/usr/local/lib/inkberry
data=/var/lib/inkberry
unit=/etc/systemd/system/inkberry.service
helper=/etc/systemd/system/inkberry-system # .path and .service
wishes=/run/inkberry
choice=/etc/default/inkberry
fake=/fake
export fake address release
PATH=$fake/bin:$PATH

# ---- Stand-ins

mkdir -p $fake/bin
cat >$fake/bin/systemctl <<'EOF'
#!/bin/sh
# Units are files: active.NAME and enabled.NAME. `broken` is a program that ends at once.
set -e
echo "$*" >>$fake/calls
now=
for arg; do
  shift
  case $arg in --now) now=1 ;; -*) ;; *) set -- "$@" "$arg" ;; esac
done
case $1 in
  is-active | is-enabled) [ -e "$fake/${1#is-}.${2%.service}" ] || [ -e "$fake/${1#is-}d.${2%.service}" ] ;;
  enable) touch "$fake/enabled.$2"; [ -z "$now" ] || touch "$fake/active.$2" ;;
  disable) rm -f "$fake/enabled.$2"; [ -z "$now" ] || rm -f "$fake/active.$2" ;;
  start | restart) rm -f "$fake/active.$2"; [ -e $fake/broken ] || touch "$fake/active.$2" ;;
  stop) rm -f "$fake/active.$2" ;;
  daemon-reload) ;;
  poweroff | reboot) [ ! -e $fake/stays-on ] && touch $fake/stopping ;;
  is-system-running) if [ -e $fake/stopping ]; then echo stopping; exit 1; fi; echo running ;;
  *) echo "systemctl: $1 has no stand-in" >&2; exit 1 ;;
esac
EOF
cat >$fake/bin/dpkg <<'EOF'
#!/bin/sh
cat $fake/architecture
EOF
cat >$fake/bin/curl <<'EOF'
#!/bin/sh
for arg; do
  shift
  case $arg in "$address"/*) [ -e $fake/no-network ] || arg=file://$release/${arg##*/} ;; esac
  set -- "$@" "$arg"
done
exec /usr/bin/curl "$@" --proto =https,file
EOF
cat >$fake/bin/findmnt <<'EOF'
#!/bin/sh
cat $fake/root-file-system
EOF
printf '#!/bin/sh\necho "sleep $*" >>%s/calls\n' $fake >$fake/bin/sleep
cat >$fake/bin/cut <<'EOF'
#!/bin/sh
for arg; do
  shift
  [ "$arg" != /proc/uptime ] || arg=$fake/uptime
  set -- "$@" "$arg"
done
exec /usr/bin/cut "$@"
EOF
chmod +x $fake/bin/*

# A release with a stand-in for the program. $2: more bytes in the archive.
make_release() {
  rm -rf $release
  mkdir -p $release/files
  for name in arm64 armv6; do
    cat >$release/files/inkberry <<EOF
#!/bin/sh
case "\$*" in
  --version) echo "inkberry $1 $name" ;;
  "panel list")
    echo 'inky-7: Inky 7", six colours'
    echo 'wave-7.3: Wave 7.3", six colours (untested)'
    echo 'wave-7.5: Wave 7.5", black and white (untested)' ;;
  "panel find") [ ! -e $fake/no-eeprom ] ;;
  "panel test"*)
    [ ! -e $fake/no-panel ] || { echo "the EEPROM of the panel, /dev/i2c-1: no answer" >&2; exit 1; }
    echo "\$(id -un): \$(id -nG)" >>$fake/cards
    echo "\$*" >$fake/tested ;;
esac
EOF
    chmod 755 $release/files/inkberry
    cp $source/packaging/inkberry.service $source/packaging/inkberry-system.* \
      $source/packaging/system.sh $release/files
    echo notices >$release/files/THIRD-PARTY.txt
    head -c "${2-0}" /dev/urandom >$release/files/more
    tar -czf $release/inkberry-$name.tar.gz -C $release/files .
  done
  (cd $release && sha256sum ./*.tar.gz | sed 's| \./| |' >SHA256SUMS)
}

# ---- Helpers

line="curl -fsSL $address/install.sh | sudo sh" # what people paste
command="$line -s -- --panel"
cp /etc/passwd /etc/group /etc/shadow /etc/gshadow /root
cp /read-only/config.txt /root

# A board that has never seen Inkberry, with SPI and I2C off.
new_board() {
  test_name=$1
  rm -rf $lib /usr/local/lib/python3 /usr/local/bin/inkberry $data $unit $helper.* \
    $choice /etc/modules-load.d/inkberry.conf /boot/firmware /run/inkberry*
  find $fake /small -mindepth 1 -maxdepth 1 ! -name bin -exec rm -rf {} +
  [ ! -L /usr/local/lib ] || rm /usr/local/lib
  mkdir -p /boot/firmware /usr/local/lib
  cp /root/config.txt $boot
  cp /root/passwd /root/group /root/shadow /root/gshadow /etc
  for group in spi i2c gpio; do groupadd --system $group; done
  pins_off
  echo arm64 >$fake/architecture
  echo ext4 >$fake/root-file-system
  echo 300.12 2000.34 >$fake/uptime
  chmod 777 $fake
  make_release 1.0
}

pins_on() { touch /dev/spidev0.0 /dev/i2c-1; }
pins_off() { rm -f /dev/spidev0.0 /dev/i2c-1; }
restart_board() { rm -f /run/inkberry-restart; pins_on; }
set_up() { mkdir -p $data; echo 'lang = "en"' >$data/settings.toml; }

# An installed and set-up Inkberry 1.0.
running_board() {
  new_board "$1"
  pins_on
  printf '[all]\ndtparam=i2c_arm=on\ndtparam=spi=on\ndtoverlay=spi0-0cs\n' >>$boot
  set_up
  works
  : >$fake/calls
}

run() { sh "$install" "$@" >$fake/out 2>&1; }

# As people run it: the script comes through a pipe, and $1 is typed at the terminal.
typing() {
  typed=$1
  shift
  # shellcheck disable=SC2016 # the inner shell reads the names
  printf '%b' "$typed" | install=$install options="$*" \
    script --quiet --return --command 'cat "$install" | sh -s -- $options' /dev/null >$fake/out 2>&1
}

complain() {
  echo "FAILED: $test_name: $1" >&2
  sed 's/^/  | /' $fake/out >&2
  exit 1
}
works() { run "$@" || complain "the installer failed"; }
# shellcheck disable=SC2120 # the arguments come through changes_nothing
fails() { if run "$@"; then complain "the installer should have failed"; fi; }
says() { grep -qF -- "$1" $fake/out || complain "it does not say: $1"; }
says_not() { if grep -qF -- "$1" $fake/out; then complain "it says: $1"; fi; }
says_line() { grep -qxF -- "$1" $fake/out || complain "no line is: $1"; }
is() { [ "$1" = "$2" ] || complain "expected '$2', found '$1'"; }
there() { [ -e "$1" ] || complain "$1 is missing"; }
gone() { if [ -e "$1" ] || [ -L "$1" ]; then complain "$1 is there"; fi; }
called() { grep -qxF -- "$1" $fake/calls || complain "not called: systemctl $1"; }
not_called() { if grep -qF -- "$1" $fake/calls 2>/dev/null; then complain "called: systemctl $1"; fi; }
version() { is "$(/usr/local/bin/inkberry --version)" "inkberry $1"; }

# Everything that the installer may touch, as text.
state() {
  find /boot/firmware/ /etc/passwd /etc/group /etc/systemd/system /etc/modules-load.d /etc/default \
    /usr/local/ /small $data $fake/active.* $fake/enabled.* \
    ! -type d -exec sha256sum {} + 2>/dev/null | sort -k 2
  find /usr/local/ /etc/systemd /var/lib/inkberry -type d 2>/dev/null | sort
}
changes_nothing() {
  state >$fake/before
  "$@"
  state >$fake/after
  cmp -s $fake/before $fake/after || { diff $fake/before $fake/after >&2 || true; complain "something has changed"; }
}

is_complete() {
  there $lib/THIRD-PARTY.txt
  gone $lib/new
  there $unit
  there $lib/system.sh
  there $helper.service
  there $helper.path
  there $fake/enabled.inkberry-system.path
  there $fake/active.inkberry-system.path
  is "$(cat /etc/modules-load.d/inkberry.conf)" i2c-dev
  is "$(grep -cx dtoverlay=spi0-0cs $boot)" 1
  gone $boot.new
  there $fake/enabled.inkberry
  is "$(id -nG _inkberry | tr ' ' '\n' | sort | xargs)" "_inkberry gpio i2c spi"
}

# ---- The first installation

new_board "a new board"
works
is_complete
version "1.0 arm64"
head -n 6 $boot | cmp -s - /root/config.txt || complain "the user's own lines have changed"
is "$(tail -n 6 $boot | xargs)" "# Inkberry [all] dtoverlay= dtparam=i2c_arm=on dtparam=spi=on dtoverlay=spi0-0cs"
is "$(stat -c %U:%a $lib/inkberry)" root:755
is "$(stat -c %U:%a $lib/system.sh)" root:644
is "$(getent passwd _inkberry | cut -d: -f6,7)" "$data:/usr/sbin/nologin"
says "sudo reboot"
says "connect again"
says_line "  $line"
not_called "start inkberry"
gone $fake/cards
cp $boot /root/after.txt

test_name="again without a restart"
works
says "sudo reboot"
not_called "start inkberry"

test_name="again after the restart"
restart_board
works
is_complete
cmp -s $boot /root/after.txt || complain "config.txt has changed again"
is "$(cut -d: -f1 $fake/cards)" _inkberry
for group in spi i2c gpio; do grep -qw $group $fake/cards || complain "the card was drawn without $group"; done
there $fake/active.inkberry
says "Point the camera of your phone"
says_not "with your settings"

new_board "SPI and I2C are on, but the kernel holds the chip select"
pins_on
works
says "sudo reboot"
works
says "sudo reboot"
not_called "start inkberry"
restart_board
works
there $fake/active.inkberry

new_board "a config.txt that does not end in a new line"
printf 'dtparam=audio=on' >$boot
works
is "$(head -n 1 $boot)" dtparam=audio=on
is_complete

new_board "a system that has the lines already"
printf 'dtparam=i2c_arm=on\ndtparam=spi=on\ndtoverlay=spi0-0cs\n' >$boot
cp $boot /root/before.txt
pins_on
works
cmp -s $boot /root/before.txt || complain "config.txt has changed"
there $fake/active.inkberry

new_board "the lines are there, but for another model"
restart_board
printf '[pi5]\ndtparam=i2c_arm=on\ndtparam=spi=on\ndtoverlay=spi0-0cs\n' >>$boot
works
is "$(tail -n 6 $boot | head -n 2 | xargs)" "# Inkberry [all]"
says "sudo reboot"

new_board "SPI is turned off further down"
works
echo dtparam=spi=off >>$boot
restart_board
works
is "$(grep '^dtparam=spi=' $boot | tail -n 1)" dtparam=spi=on
says "sudo reboot"
cp $boot /root/before.txt
restart_board
works
cmp -s $boot /root/before.txt || complain "config.txt has changed again"

new_board "a restart that did not bring the devices"
works
rm /run/inkberry-restart
works
says "already restarted"

new_board "files in a folder"
mkdir "/root/my release #1"
cp $release/*.* $release/SHA256SUMS "/root/my release #1"
touch $fake/no-network
works --from "/root/my release #1"
is_complete
says_line "  sudo sh '/root/my release #1/install.sh' --from '/root/my release #1'"
for folder in /root/none /root; do
  changes_nothing fails --from $folder
  says "There is no SHA256SUMS in the folder $folder"
done
changes_nothing fails --from

new_board "a person who is called inkberry"
useradd --create-home inkberry
works
is "$(id -nG inkberry)" inkberry
works --uninstall --delete-data
id inkberry >/dev/null || complain "the person was deleted"

new_board "a 32-bit system"
echo armhf >$fake/architecture
works
version "1.0 armv6"
says "64-bit"

new_board "a panel that does not answer"
restart_board
printf '[all]\ndtparam=i2c_arm=on\ndtparam=spi=on\ndtoverlay=spi0-0cs\n' >>$boot
touch $fake/no-panel
fails
says "the EEPROM of the panel"
says "push the panel"
says "connect again"
says_line "  $line"
there $fake/enabled.inkberry

# ---- A panel that does not say which one it is

new_board "a panel without an EEPROM"
restart_board
cp /root/after.txt $boot
touch $fake/no-eeprom
typing '7,5\n1\n' || complain "the installer failed"
says '  1) Wave 7.5", black and white (untested)'
says '  2) It is not in this list'
says "$command ask"
is "$(cat $fake/tested)" "panel test --panel wave-7.5"
is "$(tail -n 1 $choice)" 'PANEL="--panel wave-7.5"'
is "$(stat -c %U:%a $choice)" root:644
there $fake/active.inkberry

test_name="an update keeps the choice"
set_up
rm $fake/tested
make_release 2.0
changes_choice() { cp $choice /root/choice; "$@"; ! cmp -s $choice /root/choice; }
if changes_choice works; then complain "the choice has changed"; fi
version "2.0 arm64"
gone $fake/tested

test_name="another choice, by name"
works --panel wave-7.3
is "$(cat $fake/tested)" "panel test --panel wave-7.3"
is "$(tail -n 1 $choice)" 'PANEL="--panel wave-7.3"'

test_name="another choice, by number"
typing 'x\n\n.\n5\n7\nx\n\n0\n9\n99999999999999999999\n2 3\n$\n1\n' --panel ask || complain "the installer failed"
says 'The sizes are 7 7.3 7.5'
is "$(cat $fake/tested)" "panel test --panel inky-7"

test_name="another choice, without the size"
typing '0\n2\n' --panel ask || complain "the installer failed"
says '  1) Inky 7", six colours'
says '  4) It is not in this list'
is "$(cat $fake/tested)" "panel test --panel wave-7.3"

test_name="no answer"
cp $choice /root/choice
if typing '' --panel ask; then complain "the installer should have failed"; fi
says "$command NAME"
if typing '7.5\n' --panel ask; then complain "the installer should have failed"; fi
says "$command NAME"
says "docs/hardware/README.md#all-sizes" # with the list, before the answer
says "$command ask"
cmp -s $choice /root/choice || complain "the choice has changed"

test_name="a panel that is found again"
rm $fake/no-eeprom
works --panel ask
gone $choice
is "$(cat $fake/tested)" "panel test"

for typed in 4 none; do
  new_board "a panel without an EEPROM, answer $typed"
  restart_board
  cp /root/after.txt $boot
  touch $fake/no-eeprom
  # One that has worked before, but no phone has signed in that could say what is wrong.
  mkdir -p $data
  echo '"inky-7"' >$data/panel.json
  if [ $typed = 4 ]; then
    if typing '0\n4\n'; then complain "the installer should have failed"; fi
    says "cannot drive"
    gone $fake/enabled.inkberry
    gone $data/panel.json
  else
    fails
    says "$command NAME"
  fi
  gone $choice
  gone $fake/tested
done

test_name="the command for a release in a folder"
mkdir -p "/root/my release #1"
cp $release/*.* $release/SHA256SUMS "/root/my release #1"
fails --from "/root/my release #1"
says "sudo sh '/root/my release #1/install.sh' --from '/root/my release #1' --panel NAME"

new_board "a panel by name at the first installation"
touch $fake/no-eeprom
works --panel wave-7.5
says "sudo reboot"
says_line "  $command wave-7.5"
restart_board
works
is "$(cat $fake/tested)" "panel test --panel wave-7.5"

test_name="a chosen panel that does not answer"
touch $fake/no-panel
fails
says "$command ask"

test_name="the removal forgets it"
mkdir -p $data
echo '"wave-7.5"' >$data/panel.json
works --uninstall
gone $choice
gone $data/panel.json

new_board "a panel that nobody knows"
for name in wave-7 wave-7x3 "" -x; do
  changes_nothing fails --panel "$name"
done
changes_nothing fails --panel wave-7
says "wave-7.3: Wave"
changes_nothing fails --panel
changes_nothing fails --uninstall --panel wave-7.3

# ---- Updates

running_board "an update"
make_release 2.0
works
is_complete
version "2.0 arm64"
is "$($lib/inkberry.old --version)" "inkberry 1.0 arm64"
called "restart inkberry"
gone $fake/cards
says "with your settings"
says_not "camera"

test_name="an update while the panel sits loose"
touch $fake/no-eeprom
echo '"inky-7"' >$data/panel.json
works
there $fake/active.inkberry
if typing '' --panel ask; then complain "the installer should have failed"; fi
says "$command NAME"
rm $fake/no-eeprom $data/panel.json

test_name="the same version again"
works
is "$($lib/inkberry.old --version)" "inkberry 1.0 arm64"

test_name="the way back"
make_release 3.0
touch $fake/broken
fails
says "sudo mv $lib/inkberry.old $lib/inkberry"
mv $lib/inkberry.old $lib/inkberry
version "2.0 arm64"

running_board "an update from a version that could not switch the board off"
rm $helper.* $lib/system.sh $fake/*.inkberry-system.path
works
is_complete

test_name="two installers at once"
flock --no-fork /run/inkberry.lock sh -c "touch $fake/locked; exec /usr/bin/sleep 60" &
other=$!
until [ -e $fake/locked ]; do :; done
rm $fake/locked
mkdir $lib/new
touch $lib/new/inkberry $boot.new $choice.new $helper.path.new # what the other one is at
changes_nothing fails
says "Another installation is running"
kill $other
wait $other || true

# ---- What the program asks of root

wish() { rm -rf $wishes; mkdir $wishes; touch $wishes/"$1"; : >$fake/calls; }
# As the unit does it.
helps() {
  sh -c "$(sed -n 's/^ExecStart=//p' $helper.service)" >$fake/out 2>&1 || complain "the script failed"
  sh -c "$(sed -n 's/^ExecStopPost=//p' $helper.service)" >>$fake/out 2>&1 ||
    complain "the end of the script failed"
}
# All that happened, in this order.
happened() { is "$(paste -sd , $fake/calls)" "$1"; }
word() { is "$(cat /run/inkberry-system)" "$1"; }

for pair in off:poweroff restart:reboot; do
  wish=${pair%:*} call=${pair#*:}
  running_board "the wish $wish"
  wish "$wish"
  helps
  grep -qx "PathExists=$wishes/$wish" $helper.path || complain "nobody sees the wish"
  # The answer reaches the phone first, and systemd does not give up on short runs.
  happened "sleep 5,$call,sleep 30,sleep 3,is-system-running"
  gone "$wishes/$wish"
  word "$wish"
  is "$(stat -c %U:%a /run/inkberry-system)" root:644

  running_board "the wish $wish, but the board has just started"
  wish "$wish"
  echo 299.99 1.00 >$fake/uptime
  helps
  happened "sleep 3"
  gone "$wishes/$wish"
  word early
  rm $fake/uptime
  wish "$wish"
  helps
  not_called "$call" # it does not know when it started

  running_board "the wish $wish, but there is an installation"
  wish "$wish"
  flock /run/inkberry.lock sh $lib/system.sh >$fake/out 2>&1 || complain "the script failed"
  not_called "$call"
  gone "$wishes/$wish"
  word "failed-$wish"

  running_board "the wish $wish, but the system does not do it"
  wish "$wish"
  touch $fake/stays-on
  helps
  called "$call"
  gone "$wishes/$wish"
  word "failed-$wish"

  running_board "the wish $wish, and the script is killed"
  for left in other $wish; do
    wish "$left"
    echo "$wish" >/run/inkberry-system
    sh $lib/system.sh ended
    word "failed-$wish"
    gone "$wishes/$wish"
  done

  running_board "the wish $wish is taken back in the last moment"
  wish "$wish"
  mkdir $fake/late
  cat >$fake/late/rm <<EOF
#!/bin/sh
/usr/bin/rm -f $wishes/$wish
exec /usr/bin/rm "\$@"
EOF
  chmod +x $fake/late/rm
  PATH=$fake/late:$PATH sh $lib/system.sh >$fake/out 2>&1 || true
  not_called "$call"
  sh $lib/system.sh ended
  word "failed-$wish"
done

running_board "a wish that nobody knows"
for name in update offf "off restart" .off; do
  wish "$name"
  helps
  happened "sleep 3"
  there $wishes/"$name"
done
gone /run/inkberry-system

running_board "a wish that is something else"
sha256sum /etc/passwd >/root/passwd.sum
wish other
ln -s /etc/passwd $wishes/off
helps
called poweroff
gone $wishes/off
rm $fake/stopping
wish other
mkdir $wishes/restart
ln -s /etc $wishes/restart/etc
helps
called reboot
gone $wishes/restart
sha256sum --check --status /root/passwd.sum || complain "it has followed a link"

# ---- What it refuses

new_board "not root"
as_nobody() {
  if runuser -u nobody -- sh "$install" >$fake/out 2>&1; then complain "it should have failed"; fi
}
changes_nothing as_nobody
says "sudo"

new_board "a computer with another processor"
echo amd64 >$fake/architecture
changes_nothing fails
says "amd64"

new_board "a system without config.txt"
rm $boot
changes_nothing fails
says "Raspberry Pi OS"

new_board "wrong options"
changes_nothing fails --delete-data
changes_nothing fails --what
says "usage"

new_board "a card that forgets everything at a restart"
echo overlay >$fake/root-file-system
changes_nothing fails
says "Overlay File System"
changes_nothing fails --uninstall

for state_of_inkypi in active enabled; do
  new_board "InkyPi is $state_of_inkypi"
  touch $fake/$state_of_inkypi.inkypi
  changes_nothing fails
  says "InkyPi"
  says "sudo systemctl disable --now inkypi"
  not_called "disable"
  not_called "stop"
done

new_board "an unknown program uses the panel"
pins_on
touch /root/inkberry-notes
tail -f /root/inkberry-notes /dev/spidev0.0 >/dev/null 2>&1 &
other=$!
until find /proc/$other/fd -lname /dev/spidev0.0 | grep -q .; do :; done
changes_nothing fails
says "tail -f /root/inkberry-notes /dev/spidev0.0"
kill $other

new_board "an Inkberry that was started by hand uses the panel"
pins_on
cp "$(command -v tail)" /root/inkberry
/root/inkberry -f /root/inkberry-notes /dev/spidev0.0 >/dev/null 2>&1 &
other=$!
until find /proc/$other/fd -lname /dev/spidev0.0 | grep -q .; do :; done
changes_nothing fails
says "/root/inkberry -f /root/inkberry-notes /dev/spidev0.0"
kill $other

running_board "a wrong checksum"
make_release 2.0
echo x >>$release/inkberry-arm64.tar.gz
changes_nothing fails
says "its checksum is wrong. Nothing was changed"
new_board "a wrong checksum at first"
echo x >>$release/inkberry-arm64.tar.gz
changes_nothing fails

new_board "no checksum for the file"
sed -i /arm64/d $release/SHA256SUMS
changes_nothing fails

new_board "a program that cannot start"
cat >$release/files/inkberry <<'EOF'
#!/bin/sh
echo "version GLIBC_2.36 not found" >&2
exit 1
EOF
tar -czf $release/inkberry-arm64.tar.gz -C $release/files .
(cd $release && sha256sum inkberry-arm64.tar.gz >SHA256SUMS)
changes_nothing fails
says "Raspberry Pi OS 12"

running_board "no network"
touch $fake/no-network
changes_nothing fails
says "network"
says "Nothing was changed"

# ---- Disks

new_board "a boot partition that cannot be written"
rm -r /boot/firmware
ln -s /read-only /boot/firmware
changes_nothing fails
says "cannot be written"
gone /run/inkberry-restart
rm /boot/firmware

new_board "a full boot partition"
cp $boot /small
rm -r /boot/firmware
ln -s /small /boot/firmware
head -c 2000000 /dev/zero >/small/full 2>/dev/null || true
changes_nothing fails
says "cannot be written"
gone /run/inkberry-restart
rm /boot/firmware

new_board "a full boot partition at the removal"
works
set_up
cp $boot /small
rm -r /boot/firmware
ln -s /small /boot/firmware
head -c 2000000 /dev/zero >/small/full 2>/dev/null || true
fails --uninstall --delete-data
says "cannot be written"
says "Then repeat the command."
rm /small/full
works --uninstall --delete-data
cmp -s $boot /root/config.txt || complain "config.txt is not as before"
gone $data
rm /boot/firmware

for size in 2000000 520000; do # the archive does not fit, or only what is in it
  new_board "a full disk, $size bytes"
  make_release 1.0 $size
  rm -r /usr/local/lib
  ln -s /small /usr/local/lib
  changes_nothing fails
  says "space"
done

# ---- Interruptions

new_board "a script that arrives in part"
length=$(wc -c <"$install")
arrives_in_part() { head -c "$part" "$install" | sh >$fake/out 2>&1 || true; }
part=1
while [ "$part" -lt $((length - 1)) ]; do # the last byte ends the line
  changes_nothing arrives_in_part
  if [ "$part" -lt $((length - 440)) ]; then part=$((part + 397)); else part=$((part + 1)); fi
done

new_board "a script from a pipe"
sh <"$install" >$fake/out 2>&1 || complain "the installer failed"
is_complete

# Every program that the installer calls counts the calls. One call ends the installer, or fails.
mkdir -p /counting
for name in awk chmod cmp cp curl cut find findmnt getent grep head id ln mkdir mv rm rmdir runuser sed \
  flock sha256sum sync systemctl tar touch tr useradd userdel usermod; do
  real=$(command -v $name)
  cat >/counting/$name <<EOF
#!/bin/sh
echo >>$fake/count
if [ "\$(wc -l <$fake/count)" -eq "\$(cat $fake/end-at)" ]; then
  [ "\$(cat $fake/signal)" = none ] || kill -\$(cat $fake/signal) "\$(cat $fake/installer)"
  exit 1
fi
exec $real "\$@"
EOF
  chmod +x /counting/$name
done

cat >/root/start <<'EOF'
echo $$ >$fake/installer
PATH=/counting:$PATH exec sh "$@"
EOF

# Runs the installer until its call $1 and gives whether it got that far.
interrupted() {
  end_at=$1 signal=$2
  shift 2
  : >$fake/count
  echo "$end_at" >$fake/end-at
  echo "$signal" >$fake/signal
  chmod 666 $fake/count
  # The outer braces take the shell's own remark that the installer was killed.
  { sh /root/start "$install" "$@" >$fake/out 2>&1; } 2>/dev/null ||
    [ "$signal" != none ] || grep -qE '[Rr]epeat|put sudo|Raspberry Pi OS 12|journalctl' $fake/out ||
    complain "it does not say how to go on"
  [ "$(wc -l <$fake/count)" -ge "$end_at" ]
}

for signal in KILL TERM none; do # none: only the call fails
  at=1
  while new_board "$signal at call $at" && interrupted $at "$signal"; do
    # The board still starts: config.txt is the old one or the new one, never a part.
    cmp -s $boot /root/config.txt || cmp -s $boot /root/after.txt || complain "a damaged config.txt"
    works
    restart_board
    works
    is_complete
    version "1.0 arm64"
    at=$((at + 1))
  done
  [ $at -gt 15 ] || complain "only $at calls"
  echo "first installation: $signal at each of $((at - 1)) calls"

  at=1
  while running_board "update, $signal at call $at" && make_release 2.0 && interrupted $at "$signal"; do
    case $(/usr/local/bin/inkberry --version) in
      "inkberry 1.0 arm64" | "inkberry 2.0 arm64") ;;
      *) complain "no program that works" ;;
    esac
    works
    is_complete
    version "2.0 arm64"
    is "$($lib/inkberry.old --version)" "inkberry 1.0 arm64"
    there $fake/active.inkberry
    gone $unit.new
    gone $helper.path.new
    gone $helper.service.new
    at=$((at + 1))
  done
  echo "update: $signal at each of $((at - 1)) calls"

  at=1
  while new_board "choice, $signal at call $at" && touch $fake/no-eeprom && interrupted $at "$signal" --panel wave-7.5; do
    [ "$signal" = KILL ] || gone $choice.new
    works --panel wave-7.5
    restart_board
    works
    is_complete
    is "$(tail -n 1 $choice)" 'PANEL="--panel wave-7.5"'
    at=$((at + 1))
  done
  echo "choice: $signal at each of $((at - 1)) calls"

  at=1
  while new_board "removal, $signal at call $at" && works && interrupted $at "$signal" --uninstall; do
    works --uninstall
    gone $lib
    gone $unit
    gone $helper.path
    gone $helper.service
    gone $fake/enabled.inkberry-system.path
    cmp -s $boot /root/config.txt || complain "config.txt is not as before"
    at=$((at + 1))
  done
  echo "removal: $signal at each of $((at - 1)) calls"
done

# ---- Removal

new_board "removal"
works
set_up
works --uninstall
gone $lib
gone $unit
gone /usr/local/bin/inkberry
gone /etc/modules-load.d/inkberry.conf
gone $fake/enabled.inkberry
gone $helper.path
gone $helper.service
gone $fake/enabled.inkberry-system.path
gone $fake/active.inkberry-system.path
cmp -s $boot /root/config.txt || complain "config.txt is not as before"
there $data/settings.toml
says "$data"
test_name="removal again, with the data"
works --uninstall --delete-data
gone $data
if id _inkberry >/dev/null 2>&1; then complain "the user is still there"; fi

new_board "removal, when others have added lines to config.txt"
for time in first second; do
  works
  [ $time = second ] || echo dtoverlay=other >>$boot
  works --uninstall
  is "$(tail -n 4 $boot | xargs)" "dtoverlay=nospi10 [all] dtoverlay= dtoverlay=other"
done

new_board "removal while InkyPi needs the lines"
works
touch $fake/enabled.inkypi
works --uninstall
is "$(grep -cx dtoverlay=spi0-0cs $boot)" 1
there $fake/enabled.inkypi

# ---- The real release, if tools/release has made one for this processor

if [ -e $source/target/release-files/SHA256SUMS ] && [ "$(/usr/bin/dpkg --print-architecture)" = arm64 ]; then
  new_board "the real release"
  release=$source/target/release-files
  works
  is_complete
  runuser -u _inkberry -- /usr/local/bin/inkberry render weather --out /tmp/pictures >$fake/out 2>&1 ||
    complain "the program does not draw"
  echo "real release: installed, draws"

  # What a phone does with a plugin in a file: it sends it, reads the page before and accepts.
  test_name="a plugin from a file"
  pages=http://localhost:8080
  set_up
  hash=$(printf phone | sha256sum | cut -d ' ' -f 1)
  echo "[{\"id\":1,\"hash\":\"$hash\",\"name\":\"Phone\",\"since\":null,\"seen\":null}]" >$data/phones.json
  chown -R _inkberry $data
  tar -czf /tmp/countdown.tar.gz -C $source/examples countdown
  runuser -u _inkberry -- /usr/local/bin/inkberry run $data --virtual >$fake/out 2>&1 &
  board=$!
  # Prints where the answer leads to. The page comes into $fake/page.
  phone() {
    /usr/bin/curl --silent --cookie inkberry=phone --header "Origin: $pages" --max-time 60 \
      --retry 20 --retry-connrefused --retry-delay 1 \
      --output $fake/page --write-out '%{redirect_url}' "$@" || complain "the pages do not answer"
  }
  check=$(phone --form archive=@/tmp/countdown.tar.gz $pages/install/file)
  before=
  for _ in $(seq 30); do
    before=$(phone "$check")
    [ -z "$before" ] || break
    /usr/bin/sleep 1 # it is still reading
  done
  is "$before" "$check/0"
  phone "$before" >/dev/null
  grep -q 'name="seen" value="none"' $fake/page || complain "there is no page before"
  gone $data/plugins/countdown
  is "$(phone --data seen=none "$before")" "$pages/plugins/add/countdown?installed"
  there $data/plugins/countdown/plugin.toml
  there $data/plugins/countdown/.source.json
  kill $board
  wait $board || true
  echo "real release: installs a plugin from a file"
fi

# ---- The files themselves

test_name="the units"
cp $source/packaging/inkberry.service $source/packaging/inkberry-system.* /tmp
mkdir -p $lib
touch $lib/inkberry
chmod +x $lib/inkberry
systemd-analyze verify /tmp/inkberry.service /tmp/inkberry-system.* >$fake/out 2>&1 || complain "systemd does not accept it"
[ ! -s $fake/out ] || complain "systemd has remarks"
systemd-analyze security --offline=true --threshold=20 /tmp/inkberry.service >$fake/out 2>&1 ||
  complain "it is confined too little"

test_name="the address"
grep -o 'https://[^ ]*install\.sh' $source/docs/install.md | sort -u >$fake/out
is "$(cat $fake/out)" "$address/install.sh"

shellcheck $install $source/packaging/system.sh $source/packaging/test/run.sh $source/tools/installer
echo "installer: passed"
