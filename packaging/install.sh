#!/bin/sh
# Installs Inkberry on Raspberry Pi OS, updates it, or removes it. docs/install.md explains it.
#
# Everything happens in functions, and only the last line, in braces, calls them: a script that
# arrives only in part does nothing. Each step may be repeated, so an interrupted run is simply run again.
#
# For the button "Update", system.sh calls it with --no-start --release TAG. docs/release.md says what
# that has to do in every version.
set -eu

# The project's address. docs/install.md and system.sh repeat it, and tools/installer compares.
ADDRESS=https://github.com/v-murygin/inkberry
DOWNLOADS=$ADDRESS/releases/latest/download

SYSTEM_USER=_inkberry # the underscore keeps it apart from people, as is usual on Debian
GROUPS_OF_PINS="spi i2c gpio"
LIB=/usr/local/lib/inkberry # the program, the one before it with .old, and the notices
COMMAND=/usr/local/bin/inkberry
DATA=/var/lib/inkberry
UNITS=/etc/systemd/system # with the program's own and the two that do what it asks of root
CHOICE=/etc/default/inkberry # which panel it is, if the panel does not say so; the unit reads it
REMEMBERED=$DATA/panel.json # which panel has worked last; the program writes it
TRYING=$LIB/trying # there while system.sh tries a new version
WORD=/run/inkberry-system # what system.sh has said last
BOOT=/boot/firmware/config.txt
MODULES=/etc/modules-load.d/inkberry.conf
RESTART_NEEDED=/run/inkberry-restart # /run is empty after a restart
LOCK=/run/inkberry.lock              # system.sh takes it too, and holds it with --no-start
# What goes to the end of $BOOT. The first two lines after the title end what stands above them: a
# section for one model, and the parameters of an overlay. Inky's driver moves its chip select by
# itself, so the kernel must leave that pin alone.
BOOT_LINES="# Inkberry|[all]|dtoverlay=|dtparam=i2c_arm=on|dtparam=spi=on|dtoverlay=spi0-0cs"

USAGE="usage: sudo sh install.sh [--from FOLDER] [--panel NAME | --panel ask]
       sudo sh install.sh --uninstall [--delete-data]"

main() {
  from=$DOWNLOADS
  told=
  action=install
  panel=
  delete_data=
  no_start=
  tag=
  while [ $# -gt 0 ]; do
    case $1 in
      --from)
        [ $# -gt 1 ] || fail "$USAGE"
        from=$2
        shift
        ;;
      --panel)
        [ -n "${2-}" ] || fail "$USAGE"
        panel=$2
        shift
        ;;
      --no-start) no_start=yes ;;
      --release)
        [ -n "${2-}" ] || fail "$USAGE"
        tag=$2
        from=$ADDRESS/releases/download/$2
        shift
        ;;
      --uninstall) action=uninstall ;;
      --delete-data) delete_data=yes ;;
      *) fail "$USAGE" ;;
    esac
    shift
  done
  [ -z "$delete_data" ] || [ $action = uninstall ] || fail "$USAGE"
  [ -z "$panel" ] || [ $action = install ] || fail "$USAGE"
  [ "$(id -u)" = 0 ] || fail "This needs the rights of the administrator: put sudo before sh."

  # Before the traps: clean_up would take away what the other one is working on.
  if [ -z "$no_start" ]; then
    umask 077 # the program could hold it if it could read it
    exec 9>$LOCK
    flock --timeout 10 9 || fail "Another installation is running. Wait until it has ended, then repeat the command."
  fi
  umask 022
  trap 'exit 1' HUP INT TERM
  trap clean_up EXIT
  check_card
  case $action in
    install) install ;;
    uninstall) uninstall ;;
  esac
}

say() { printf '%s\n' "$1"; }

# Says $1 and ends with $2 or 1.
fail() {
  told=yes
  printf '\n%s\n' "$1" >&2
  exit "${2:-1}"
}

# shellcheck disable=SC2317 # the trap calls it
clean_up() {
  code=$?
  rm -rf "$LIB/new" "$UNITS"/inkberry*.new "$BOOT.new" "$CHOICE.new" 2>/dev/null || true
  rmdir "$LIB" 2>/dev/null || true # only when nothing is installed
  if [ "$code" != 0 ] && [ -z "$told" ]; then
    fail "This has stopped before its end. If a line above says why, put that right.
Then repeat the command: that is always safe."
  fi
}

check_card() {
  if [ "$(findmnt --noheadings --output FSTYPE /)" = overlay ]; then
    fail "The card is protected: the next restart would undo everything. Nothing was changed.
Switch the protection off: sudo raspi-config, Performance Options, Overlay File System.
Restart the board, then repeat the command."
  fi
}

# ---- Installing and updating

install() {
  check_system
  check_other_programs
  [ -z "$no_start" ] || [ "$(state_of_pins)" = on ] ||
    fail "This version needs a restart of the board. Install it at a computer. Nothing was changed." 3
  fetch
  check_name
  turn_on_pins
  make_user
  put_in_place
  case $panel in '' | ask) ;; *) keep_choice "$panel" ;; esac
  [ -n "$no_start" ] || start
}

check_system() {
  architecture=$(dpkg --print-architecture)
  # The processor alone does not tell: a 32-bit system may run on a 64-bit kernel.
  case $architecture in
    arm64) archive=inkberry-arm64.tar.gz ;;
    armhf) archive=inkberry-armv6.tar.gz ;;
    *) fail "Inkberry runs on a Raspberry Pi. This computer is of another kind: $architecture." ;;
  esac
  # shellcheck disable=SC2086 # one word for each group
  if [ ! -f $BOOT ] || ! getent group $GROUPS_OF_PINS >/dev/null; then
    fail "This is not Raspberry Pi OS 12 or newer: $BOOT or one of the groups $GROUPS_OF_PINS is missing.
Nothing was changed."
  fi
}

check_other_programs() {
  if uses_inkypi; then
    fail "InkyPi is installed here, and a panel can serve only one program. Nothing was changed.

To use Inkberry instead, switch InkyPi off and repeat the installation:
  sudo systemctl disable --now inkypi
InkyPi keeps its settings. The way back:
  sudo systemctl disable --now inkberry
  sudo systemctl enable --now inkypi"
  fi
  # shellcheck disable=SC2044 # these paths have no spaces
  for file in $(find /proc/[0-9]*/fd -lname '/dev/spidev0.*' 2>/dev/null); do
    process=${file#/proc/}
    process=${process%%/*}
    # Inkberry itself may use it, but only as the service: that one is stopped before the update.
    grep -qs '/inkberry\.service$' "/proc/$process/cgroup" && continue
    command=$(tr '\0' ' ' 2>/dev/null <"/proc/$process/cmdline") || continue # it has just ended
    fail "Another program uses the panel. Nothing was changed.
Stop it, and keep it from starting with the board, then repeat the installation:
  process $process: $command"
  done
}

uses_inkypi() {
  systemctl --quiet is-active inkypi.service || systemctl --quiet is-enabled inkypi.service 2>/dev/null
}

# Everything arrives in a folder beside the program, so that putting it in place needs no more
# space and cannot stop half way through a file.
fetch() {
  say "Fetching Inkberry ..."
  rm -rf $LIB/new
  mkdir -p $LIB/new || no_space
  for file in SHA256SUMS $archive; do
    code=0
    if [ "$from" = $DOWNLOADS ] || [ -n "$tag" ]; then
      curl --fail --silent --show-error --location --proto =https \
        --connect-timeout 20 --speed-limit 1 --speed-time 60 --retry 3 \
        --output "$LIB/new/$file" "$from/$file" || code=$?
    elif [ -r "$from/$file" ]; then
      cp "$from/$file" $LIB/new || no_space
    else
      fail "There is no $file in the folder $from. Nothing was changed."
    fi
    case $code in
      0) ;;
      23) no_space ;;
      *) fail "$file could not be fetched from $from.
Nothing was changed. Check that the board has a network, then repeat the command." ;;
    esac
  done
  if ! (cd $LIB/new && grep " $archive\$" SHA256SUMS | sha256sum --check --status); then
    fail "$archive is not the file that was published: its checksum is wrong. Nothing was changed.
Repeat the command. If it happens again, do not install it, and report it to the project."
  fi
  tar -xzf "$LIB/new/$archive" -C $LIB/new --no-same-owner || no_space
  rm $LIB/new/$archive $LIB/new/SHA256SUMS
  version=$($LIB/new/inkberry --version) ||
    fail "Inkberry does not start on this system. It needs Raspberry Pi OS 12 or newer. Nothing was changed."
  if [ -n "$tag" ]; then
    case "$version " in
      "inkberry ${tag#v} "*) ;;
      *) fail "This is $version and is not $tag. Nothing was changed." ;;
    esac
  fi
}

no_space() {
  fail "Nothing could be written to $LIB. Nothing was changed.
Probably there is no space left: df -h / shows it. Then repeat the command."
}

check_name() {
  case $panel in '' | ask) return ;; esac
  panels=$($LIB/new/inkberry panel list)
  say "$panels" | cut -d : -f 1 | grep -qxF -e "$panel" ||
    fail "Inkberry knows no panel with the name $panel. Nothing was changed.
Repeat the command with one of these names, which stand before the colon:
$panels"
}

turn_on_pins() {
  pins=$(state_of_pins)
  if [ "$pins" != on ]; then
    touch $RESTART_NEEDED
    write_boot "$BOOT_LINES"
    say "Turned on SPI and I2C in $BOOT."
  fi
  echo i2c-dev >$MODULES
  sync $MODULES
}

# Gives `on` or `off`. A later line beats an earlier one, and a section may be for another model.
state_of_pins() {
  awk '
    BEGIN { for_all = 1 }
    /^\[/ { for_all = /^\[all\]/ }
    for_all && /^dtparam=i2c_arm=/ { i2c = $0 }
    for_all && /^dtparam=spi=/ { spi = $0 }
    for_all && $0 == "dtoverlay=spi0-0cs" { select = 1 }
    END { print i2c == "dtparam=i2c_arm=on" && spi == "dtparam=spi=on" && select ? "on" : "off" }
  ' $BOOT
}

# Writes config.txt anew: without the lines of an earlier installation, and with $1 at the end.
# If others have added lines after ours, the two that end what stands above stay: the lines of the
# others would otherwise fall into the section for one model.
write_boot() {
  if ! awk -v ours="$BOOT_LINES" -v new="$1" '
      BEGIN { count = split(ours, line, "|"); at = 1 }
      $0 == line[1] { at = 1 }
      at <= count && $0 == line[at] { left_out = at++; next }
      {
        for (kept = 2; kept <= left_out && kept <= 3; kept++) print line[kept]
        left_out = 0
        at = count + 1
        print
      }
      END { count = split(new, line, "|"); for (at = 1; at <= count; at++) print line[at] }
    ' $BOOT >$BOOT.new || ! sync $BOOT.new || ! mv $BOOT.new $BOOT; then
    rm -f $RESTART_NEEDED
    fail "$BOOT cannot be written, and SPI and I2C are set there. It is as it was.
Either the partition is full, or it is protected: sudo raspi-config, Performance Options,
Overlay File System. A card that has just become read-only is often worn out.
Then repeat the command."
  fi
  sync -f $BOOT
}

make_user() {
  if ! id $SYSTEM_USER >/dev/null 2>&1; then
    useradd --system --home-dir $DATA --shell /usr/sbin/nologin $SYSTEM_USER
  fi
  usermod --append --groups "$(say "$GROUPS_OF_PINS" | tr ' ' ,)" $SYSTEM_USER
}

put_in_place() {
  sync $LIB/new/*
  # The same version again must not push out the one before it. Neither must one that has never been
  # tried to the end.
  if [ -e $LIB/inkberry ] && [ ! -e $TRYING ] && ! cmp -s $LIB/new/inkberry $LIB/inkberry; then
    ln -f $LIB/inkberry $LIB/inkberry.old
    if [ -n "$no_start" ]; then
      cp $UNITS/inkberry.service $LIB/inkberry.service.old
      sync $LIB/inkberry.service.old
      sync -f $LIB
      touch $TRYING # from here on system.sh goes back if anything fails
      sync -f $LIB
    fi
  fi
  units="inkberry-system.service inkberry-system.path inkberry.service"
  if [ -n "$no_start" ]; then
    # What goes back if the new version does not run stays as it is until the trial is over.
    units=inkberry.service
    for file in system.sh inkberry-system.service inkberry-system.path; do
      mv $LIB/new/$file $LIB/new/$file.next
    done
  fi
  for unit in $units; do
    cp "$LIB/new/$unit" "$UNITS/$unit.new"
    sync "$UNITS/$unit.new"
    mv "$UNITS/$unit.new" "$UNITS/$unit"
  done
  mv -f $LIB/new/* $LIB
  ln -sfn $LIB/inkberry $COMMAND
  [ -n "$no_start" ] || rm -f "${LIB:?}"/*.next $TRYING $WORD # in this order
  sync -f $LIB
  say "Installed $version."
  if [ "$architecture" = armhf ]; then
    say "This is a 32-bit system: plugins that contain code do not run on it. On a Zero 2 W or
newer, the 64-bit Raspberry Pi OS runs them all."
  fi
}

start() {
  systemctl daemon-reload
  systemctl --quiet enable inkberry
  systemctl --quiet enable inkberry-system.service
  systemctl --quiet enable --now inkberry-system.path
  if [ -e $RESTART_NEEDED ] || [ ! -e /dev/spidev0.0 ] || [ ! -e /dev/i2c-1 ]; then
    say "
Now restart the board, because SPI and I2C start with it:
  sudo reboot
This closes the connection. After about two minutes connect again as you did before, and paste this:
  $(repeat_with "$panel")
It tests the panel, and asks which one it is if the panel does not say so.
If the panel already shows a code, you can leave this out: point the camera of your phone at the code."
    [ -e $RESTART_NEEDED ] || say "
If you have already restarted it, something else keeps SPI or I2C off. Look for lines about them in
$BOOT."
    return
  fi
  is_new=
  [ -e $DATA/settings.toml ] || is_new=yes # or not in use yet
  # Inkberry remembers a panel that has worked. If it sits loose after the setup, the phone says so.
  if [ "$panel" = ask ] || { [ ! -e $CHOICE ] && { [ -n "$is_new" ] || [ ! -e $REMEMBERED ]; }; }; then
    if runuser -u $SYSTEM_USER -- $LIB/inkberry panel find >/dev/null 2>&1; then
      rm -f $CHOICE
    else
      ask_for_panel
    fi
  fi
  if [ -n "$panel" ] || [ -n "$is_new" ]; then
    test_panel
  fi
  say "Starting Inkberry. If the panel is being drawn, this waits for the end, up to two minutes."
  systemctl restart inkberry || does_not_run
  sleep 5
  systemctl --quiet is-active inkberry || does_not_run
  if [ -n "$is_new" ]; then
    say "
Inkberry is running. In a minute the panel shows a code. Point the camera of your phone at it; the
phone has to be in the same Wi-Fi. Everything else is set there, and you can close this window."
  else
    say "Inkberry is running again, with your settings."
  fi
  say "If something goes wrong, its messages are here: journalctl -u inkberry"
}

# Asks at the terminal: the standard input may be this script itself.
ask_for_panel() {
  panels=$($LIB/inkberry panel list)
  again="One from Inky usually does: if yours is from Inky, switch the board off, push the panel
firmly onto all its pins, switch it on, connect again, and repeat the installation."
  if ! (: </dev/tty >/dev/tty) 2>/dev/null; then
    no_answer
  fi
  say "
The panel does not say which one it is. $again
" >/dev/tty
  ask_for_size
  last=$(($(say "$panels" | wc -l) + 1))
  {
    say "
Which panel is it?"
    say "$panels" | cut -d : -f 2- | awk '{ print "  " NR ")" $0 }'
    say "  $last) It is not in this list
Untested means that nobody has tried this panel with Inkberry yet. Choose only the one that you
have, because others use other pins.
Panels of one size differ in colour and version. The back of yours often names both, such as V2 or B.
How to tell them apart: https://github.com/v-murygin/inkberry/blob/main/docs/hardware/README.md#all-sizes
You can choose again at any time:
  $(repeat_with ask)"
  } >/dev/tty
  while :; do
    printf 'Number: ' >/dev/tty
    read -r answer </dev/tty || no_answer
    case $answer in
      "$last") not_in_list ;;
      '' | 0* | *[!0-9]*) ;;
      *)
        panel=$(say "$panels" | sed -n "${answer}p" 2>/dev/null | cut -d : -f 1)
        [ -z "$panel" ] || break
        ;;
    esac
    say "Type one of the numbers from 1 to $last." >/dev/tty
  done
  keep_choice "$panel"
}

# Leaves only the panels of one size in the list: there are too many for one screen.
ask_for_size() {
  all=$panels
  while :; do
    printf 'Its size in inches, such as 7.5, or 0 if you do not know it: ' >/dev/tty
    read -r size </dev/tty || no_answer
    size=$(say "$size" | tr , . | sed 's/\.0$//')
    case $size in
      0) return ;;
      '' | *[!0-9.]*) ;;
      *)
        panels=$(say "$all" | grep -F -e " $size\"") && return
        ;;
    esac
    panels=$all
    say "The sizes are $(say "$all" | sed 's/.* \([0-9.]*\)".*/\1/' | LC_ALL=C sort -nu | tr '\n' ' ')" >/dev/tty
  done
}

no_answer() {
  fail "Inkberry is installed, but the panel does not say which one it is, and nobody has answered.
$again

For another panel, repeat it with the name of yours, such as waveshare-7.5-v2, in place of NAME.
The names are in https://github.com/v-murygin/inkberry/blob/main/docs/hardware/README.md, and
\`inkberry panel list\` prints them.
  $(repeat_with NAME)"
}

not_in_list() {
  systemctl --quiet disable --now inkberry
  rm -f $CHOICE $REMEMBERED
  fail "Inkberry cannot drive this panel yet, so it does not start. Please tell the project the name of
the panel and its maker."
}

keep_choice() {
  say "# Which panel it is. To change it: $(repeat_with ask)
PANEL=\"--panel $1\"" >$CHOICE.new
  sync $CHOICE.new
  mv $CHOICE.new $CHOICE
}

# The command of this installation, with this after --panel unless it is empty.
repeat_with() {
  if [ "$from" = $DOWNLOADS ]; then
    say "curl -fsSL $DOWNLOADS/install.sh | sudo sh${1:+ -s -- --panel $1}"
  else
    say "sudo sh '$from/install.sh' --from '$from'${1:+ --panel $1}"
  fi
}

# How to choose another panel, if one was chosen.
other_panel() {
  [ ! -e $CHOICE ] || say "
If it is another panel than the chosen one:
  $(repeat_with ask)"
}

test_panel() {
  say "Drawing a test card. This takes about half a minute."
  systemctl stop inkberry
  PANEL=
  # shellcheck source=/dev/null # keep_choice writes it
  [ ! -e $CHOICE ] || . $CHOICE
  # shellcheck disable=SC2086 # an option and its value, or nothing
  runuser -u $SYSTEM_USER -- $LIB/inkberry panel test $PANEL ||
    fail "Inkberry is installed, but the panel does not answer; the line above says why.
Switch the board off, push the panel firmly onto all its pins, switch it on, connect again, and
paste this:
  $(repeat_with "$panel")$(other_panel)"
  [ -z "$PANEL" ] || say "If the panel shows no test card, look whether it sits firmly on its pins.$(other_panel)"
}

does_not_run() {
  text="Inkberry is installed but does not keep running. This shows why:
  journalctl -u inkberry -n 20$(other_panel)"
  [ ! -e $LIB/inkberry.old ] || text="$text
The way back to the version before:
  sudo mv $LIB/inkberry.old $LIB/inkberry
  sudo systemctl restart inkberry"
  fail "$text"
}

# ---- Removing

uninstall() {
  if [ -e $UNITS/inkberry-system.path ]; then
    systemctl --quiet disable --now inkberry-system.path
    rm $UNITS/inkberry-system.path
  fi
  if [ -e $UNITS/inkberry-system.service ]; then
    systemctl --quiet disable inkberry-system.service
    rm $UNITS/inkberry-system.service
  fi
  if [ -e $UNITS/inkberry.service ]; then
    say "Stopping Inkberry. If the panel is being drawn, this waits for the end, up to two minutes."
    systemctl --quiet disable --now inkberry
    rm $UNITS/inkberry.service
  fi
  systemctl daemon-reload
  rm -rf $LIB $COMMAND $CHOICE $REMEMBERED $RESTART_NEEDED $WORD
  if uses_inkypi; then
    say "SPI and I2C stay on, because InkyPi needs them."
  else
    rm -f $MODULES
    if grep -qxF "${BOOT_LINES%%|*}" $BOOT; then
      write_boot ""
    fi
  fi
  if [ -n "$delete_data" ]; then
    rm -rf $DATA
    if id $SYSTEM_USER >/dev/null 2>&1; then userdel $SYSTEM_USER; fi
    say "Inkberry and its data are removed."
  else
    say "Inkberry is removed. Your settings, lists and photos are still in $DATA.
To delete them too, repeat this with --uninstall --delete-data."
  fi
}

{ main "$@" </dev/null; exit; }
