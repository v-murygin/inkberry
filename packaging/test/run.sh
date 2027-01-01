#!/bin/sh
# Tries install.sh on a system that it may damage. tools/installer runs it in a container.
#
# The container lacks pins, a running systemd and Inkberry's releases. For these there are
# stand-ins; everything else is real: users, files, checksums, archives, full and read-only disks.
# curl is the real one too, but finds the releases in folders.
set -eu

if [ ! -e /.dockerenv ]; then
  echo "This changes the system that it runs on. Use tools/installer." >&2
  exit 2
fi

source=/src
install=$source/packaging/install.sh
project=$(sed -n 's/^ADDRESS=//p' "$install")
address=$project/releases/latest/download
release=/release   # the latest one
releases=/releases # all of them, by their tags
boot=/boot/firmware/config.txt
lib=/usr/local/lib/inkberry
data=/var/lib/inkberry
unit=/etc/systemd/system/inkberry.service
helper=/etc/systemd/system/inkberry-system # .path and .service
wishes=/run/inkberry
word=/run/inkberry-system
trying=$lib/trying
choice=/etc/default/inkberry
fake=/fake
export fake project address release releases lib trying
PATH=$fake/bin:$PATH

# ---- Stand-ins

mkdir -p $fake/bin
cat >$fake/bin/systemctl <<'EOF'
#!/bin/sh
# Units are files: active.NAME and enabled.NAME. `broken` has the versions that end at once, `blind`
# those that cannot open the panel: they end only while they are tried.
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
  start | restart)
    rm -f "$fake/active.$2"
    version=$($lib/inkberry --version) version=${version#* }
    echo "${version% *}" >$fake/running
    case " $(cat $fake/broken 2>/dev/null) " in *" ${version% *} "*) exit ;; esac
    [ ! -e $trying ] || case " $(cat $fake/blind 2>/dev/null) " in *" ${version% *} "*) exit ;; esac
    touch "$fake/active.$2"
    ;;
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
  case $arg in
    http://127.0.0.1:8080/) # `no-pages` has the versions that do not answer
      [ -e $fake/active.inkberry ] || exit 7
      case " $(cat $fake/no-pages 2>/dev/null) " in *" $(cat $fake/running) "*) exit 28 ;; esac
      exit
      ;;
    "$project"/*)
      echo "${arg#"$project"/releases/}" >>$fake/asked
      if [ ! -e $fake/no-network ]; then
        case $arg in
          */releases/latest) printf %s "$project/releases/tag/$(cat $fake/latest)"; exit ;;
          "$address"/*) arg=file://$release/${arg##*/} ;;
          *) arg=file://$releases/${arg#*/download/} ;;
        esac
      fi
      ;;
  esac
  set -- "$@" "$arg"
done
exec /usr/bin/curl "$@" --proto =https,file
EOF
cat >$fake/bin/findmnt <<'EOF'
#!/bin/sh
cat $fake/root-file-system
EOF
cat >$fake/bin/sleep <<'EOF'
#!/bin/sh
echo "sleep $*" >>$fake/calls
[ ! -e $fake/meanwhile ] || . $fake/meanwhile
EOF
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

# The next latest release, with a stand-in for the program. $2: more bytes in the archive. $3: a line
# for the head of system.sh.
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
    [ -z "${3-}" ] || sed -i "1a $3" $release/files/system.sh
    for file in "$release"/files/*.service "$release"/files/*.path "$release"/files/system.sh; do
      echo "# of $1" >>"$file"
    done
    echo notices >$release/files/THIRD-PARTY.txt
    head -c "${2-0}" /dev/urandom >$release/files/more
    tar -czf $release/inkberry-$name.tar.gz -C $release/files .
  done
  (cd $release && sha256sum ./*.tar.gz | sed 's| \./| |' >SHA256SUMS)
  cp "$install" $release
  mkdir -p "$releases/v$1"
  cp $release/*.* $release/SHA256SUMS "$releases/v$1"
  echo "v$1" >$fake/latest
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
    $choice /etc/modules-load.d/inkberry.conf /boot/firmware /run/inkberry* $releases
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
  rm $fake/asked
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
  there $fake/enabled.inkberry-system.service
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
echo 3.0 >$fake/broken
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
word() { is "$(cat $word)" "$1"; }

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
  is "$(stat -c %U:%a $word)" root:644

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
    echo "$wish" >$word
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

# Otherwise a program that somebody has taken over could keep every update away, in the terminal too.
running_board "the lock is not for the program"
holds_lock() { runuser -u _inkberry -- flock --nonblock /run/inkberry.lock true 2>/dev/null; }
if holds_lock; then complain "the program can hold the lock of the installer"; fi
rm /run/inkberry.lock # as after a start of the board
wish other
helps
there /run/inkberry.lock
if holds_lock; then complain "the program can hold the lock of the script"; fi

running_board "a wish that nobody knows"
for name in updates offf "off restart" .off; do
  wish "$name"
  helps
  happened "sleep 3"
  there $wishes/"$name"
done
gone $word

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

# ---- The update that the program asks for

updates() { wish update; helps; }
# The power was away: /run is empty, and both services start with the board.
power_returns() {
  rm -rf $wishes $word $fake/stopping $fake/meanwhile
  mkdir $wishes
  systemctl start inkberry
  helps
}
# This version runs, with all that belongs to it, and no trial is open.
whole() {
  version "$1 arm64"
  for file in $unit $helper.service $helper.path $lib/system.sh; do
    is "$(tail -n 1 "$file")" "# of $1"
  done
  gone $trying
  for file in "$lib"/*.next; do gone "$file"; done
  is "$(cat $fake/running)" "$1"
  there $fake/active.inkberry
}
# Nothing but the word of root, and the program has not even been interrupted.
stays_as_it_is() {
  changes_nothing updates
  word "$1"
  gone $wishes/update
  not_called restart
}

running_board "an update from the phone"
touch $fake/no-eeprom # nobody is there to answer a question
make_release 2.0.0
cp $data/settings.toml /root/settings.toml
updates
grep -qx "PathExists=$wishes/update" $helper.path || complain "nobody sees the wish"
is_complete
whole 2.0.0
is "$($lib/inkberry.old --version)" "inkberry 1.0 arm64"
gone $wishes/update
gone $word
gone $fake/cards
cmp -s $data/settings.toml /root/settings.toml || complain "the settings have changed"

test_name="the next one"
make_release 2.0.1
updates
whole 2.0.1
is "$($lib/inkberry.old --version)" "inkberry 2.0.0 arm64"

test_name="an update while the script has the word \`update\`"
make_release 2.0.2
# shellcheck disable=SC2016 # sleep reads it
echo 'cat /run/inkberry-system >>$fake/words 2>/dev/null || true' >$fake/meanwhile
updates
is "$(sort -u $fake/words)" update

for what in broken blind no-pages; do
  running_board "a new version that is $what"
  make_release 2.0.0
  echo 2.0.0 >$fake/$what
  cp $data/settings.toml /root/settings.toml
  updates
  whole 1.0
  gone $lib/inkberry.old
  word back
  cmp -s $data/settings.toml /root/settings.toml || complain "the settings have changed"
done

running_board "a new version that ends after most of a minute"
make_release 2.0.0
cat >$fake/meanwhile <<'EOF'
[ "$(grep -c "sleep 5" $fake/calls)" != 11 ] || rm -f $fake/active.inkberry $fake/meanwhile
EOF
updates
whole 1.0
word back

running_board "a board whose pages have another port"
make_release 2.0.0
echo 1.0 2.0.0 >$fake/no-pages
updates
whole 2.0.0

running_board "an update without a network"
make_release 2.0.0
touch $fake/no-network
stays_as_it_is network

running_board "an update when there is no release"
for name in releases v2.0 2.0.0 v2.0.0-1 'v2.0.0 x'; do
  echo "$name" >$fake/latest
  stays_as_it_is network
done

running_board "an update to what is there, or to what is older"
make_release 1.10.0
updates
whole 1.10.0
for other in 1.10.0 1.9.0; do
  make_release $other
  rm $fake/asked
  stays_as_it_is failed-update
  is "$(cat $fake/asked)" latest
done

running_board "a release that comes out during the update"
make_release 2.0.0
make_release 3.0.0
echo v2.0.0 >$fake/latest
updates
whole 2.0.0

running_board "a release with the program of another one"
make_release 2.0.0
make_release 3.0.0
cp $releases/v2.0.0/* $releases/v3.0.0
stays_as_it_is failed-update
says "is not v3.0.0"

running_board "an update with a wrong checksum"
make_release 2.0.0
echo x >>$releases/v2.0.0/inkberry-arm64.tar.gz
stays_as_it_is failed-update

running_board "an update while another program uses the panel"
make_release 2.0.0
tail -f /root/passwd /dev/spidev0.0 >/dev/null 2>&1 &
other=$!
until find /proc/$other/fd -lname /dev/spidev0.0 | grep -q .; do :; done
stays_as_it_is failed-update
kill $other

running_board "an update on a full disk"
make_release 2.0.0
mv /usr/local/lib/* /small
rmdir /usr/local/lib
ln -s /small /usr/local/lib
head -c 2000000 /dev/zero >/small/full 2>/dev/null || true
stays_as_it_is failed-update

running_board "an update during an installation"
make_release 2.0.0
wish update
flock /run/inkberry.lock sh $lib/system.sh >$fake/out 2>&1 || complain "the script failed"
word failed-update
gone $wishes/update
gone $fake/asked

running_board "a version that needs a restart of the board"
make_release 2.0.0
cp /root/config.txt $boot
stays_as_it_is terminal
is "$(tail -n 1 $fake/asked)" download/v2.0.0/install.sh

running_board "the board goes down during the trial"
make_release 2.0.0
echo "touch $fake/stopping; rm -f $fake/active.inkberry" >$fake/meanwhile
updates
there $trying
version "2.0.0 arm64"
power_returns
whole 1.0

running_board "the power goes while it goes back, and then the card is full"
make_release 2.0.0
units=${unit%/*}
mv "$units" /small/units # on one card with the program
mv /usr/local/lib/* /small
rmdir /usr/local/lib
ln -s /small /usr/local/lib
ln -s /small/units "$units"
echo "touch $fake/stopping" >$fake/meanwhile
echo 2.0.0 >$fake/broken
updates
there $trying
rm "$lib"/*.next # the first step of going back
head -c 2000000 /dev/zero >/small/full 2>/dev/null || true
power_returns
whole 1.0
word back
rm "$units"
mv /small/units "$units"

running_board "an installation in the terminal after an update that failed"
make_release 2.0.0
echo 2.0.0 >$fake/broken
updates
word back
rm $fake/broken
works
is_complete
whole 2.0.0
gone $word

test_name="an installation in the terminal after a trial without an end"
make_release 2.0.1
echo "touch $fake/stopping" >$fake/meanwhile
echo 2.0.1 >$fake/broken
updates
there $trying
rm $fake/stopping $fake/meanwhile
echo update >$word
make_release 3.0.0
works
is_complete
whole 3.0.0
gone $word
is "$($lib/inkberry.old --version)" "inkberry 2.0.0 arm64" # the last one that has worked
power_returns
whole 3.0.0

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
  flock sha256sum sleep sort sync systemctl tar touch tr useradd userdel usermod; do
  real=$(command -v $name)
  cat >/counting/$name <<EOF
#!/bin/sh
echo >>$fake/count
if [ "\$(wc -l <$fake/count)" -eq "\$(cat $fake/end-at)" ]; then
  [ "\$(cat $fake/signal)" = none ] || kill -s \$(cat $fake/signal) -- "\$(cat $fake/installer)"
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

# The same for the script of root and the installer that it starts. All their processes end at once, as
# systemd does it, and without power.
cat >/root/help <<'EOF'
echo -$$ >$fake/installer
PATH=/counting:$PATH exec sh $lib/system.sh
EOF
help_interrupted() {
  : >$fake/count
  echo "$1" >$fake/end-at
  echo "$2" >$fake/signal
  { setsid --wait sh /root/help >$fake/out 2>&1; } 2>/dev/null || true
  [ "$(wc -l <$fake/count)" -ge "$1" ]
}
ended() { sh -c "$(sed -n 's/^ExecStopPost=//p' $helper.service)" >>$fake/out 2>&1 || complain "its end failed"; }
# The new version can have a helper that is broken as well, because the old one does the work.
new_version() {
  if [ "$1" = good ]; then make_release 2.0.0; else
    make_release 2.0.0 0 "if ("
    echo 2.0.0 >$fake/broken
  fi
}
is_whole() {
  case $1-$(/usr/local/bin/inkberry --version) in
    good-*2.0.0*) whole 2.0.0 ;;
    *) whole 1.0 ;;
  esac
}

for kind in good broken; do
  for end in KILL none power; do
    at=1
    signal=$end
    [ $end != power ] || signal=KILL
    while running_board "update from the phone, $kind, $end at call $at" &&
      new_version $kind && wish update && help_interrupted $at $signal; do
      if [ $end != power ]; then
        ended
        # Whatever has happened, nothing is under way any more, and something runs. Only if going back
        # itself has failed, that waits for the next start.
        [ "$(cat $word 2>/dev/null)" != update ] || complain "it seems to be under way for ever"
        if [ $end = KILL ] || [ ! -e $trying ]; then there $fake/active.inkberry; fi
      fi
      power_returns
      is_whole $kind
      at=$((at + 1))
    done
    [ $at -gt 40 ] || complain "only $at calls"
    echo "update from the phone, $kind: $end at each of $((at - 1)) calls"
  done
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
gone $fake/enabled.inkberry-system.service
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
is "$(sed -n 's/^ADDRESS=//p' $source/packaging/system.sh)" "$project"

shellcheck $install $source/packaging/system.sh $source/packaging/test/run.sh $source/tools/installer
echo "installer: passed"
