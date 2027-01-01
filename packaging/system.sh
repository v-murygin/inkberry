#!/bin/sh
# Does as root what the program may ask for. inkberry-system.path starts it as soon as the program
# has left a file with one of these three names. Their content does not count and is never read.
# It also starts with the board, to go back if the power went while a new version was tried.
set -u

# The project's address, as in install.sh.
ADDRESS=https://github.com/v-murygin/inkberry
LIB=/usr/local/lib/inkberry
UNITS=/etc/systemd/system
TRYING=$LIB/trying        # install.sh makes it before it exchanges the program
WISHES=/run/inkberry      # the program can put anything there
WORD=/run/inkberry-system # what has become of the last wish, for the program
PAUSE=300                 # seconds after the start of the board: time to sign a stolen phone out

main() {
  umask 022
  case ${1-} in
    ended) ended ;;
    *)
      [ -e $WORD ] || after_start
      for wish in off restart update; do
        if [ -e "$WISHES/$wish" ] || [ -L "$WISHES/$wish" ]; then
          carry_out
          break
        fi
      done
      # systemd gives up on units that start five times in ten seconds.
      sleep 3
      ;;
  esac
}

# No installation may be running.
lock() {
  umask 077 # the program could hold it if it could read it
  exec 9>/run/inkberry.lock
  umask 022
  flock --nonblock 9
}

carry_out() {
  if ! lock; then
    refuse "failed-$wish"
  elif [ "$wish" != update ] && ! [ "$(cut -d . -f 1 /proc/uptime)" -ge $PAUSE ]; then
    refuse early
  else
    say "$wish"
    rm -r "${WISHES:?}/$wish" || return # the program has just taken it back
    [ "$wish" = update ] || sleep 5     # the answer has to reach the phone
    case $wish in
      off) systemctl poweroff && sleep 30 ;; # the end of the system ends this
      restart) systemctl reboot && sleep 30 ;;
      update) update ;;
    esac
  fi
}

# Has the installer of the newest release put it in place, and tries it. All this is done by the script
# of the version that is known to work.
update() {
  if [ -e $TRYING ]; then # it could not go back the last time
    go_back
    return
  fi
  # One release for all files, also if another one comes out meanwhile.
  tag=$(get --head --output /dev/null --write-out '%{url_effective}' $ADDRESS/releases/latest)
  tag=${tag##*/}
  if ! echo "$tag" | grep -qxE 'v[0-9]+\.[0-9]+\.[0-9]+'; then
    say network
    return
  fi
  own=$($LIB/inkberry --version)
  own=${own#* } own=${own%% *}
  if [ "$(printf '%s\n' "$own" "${tag#v}" | sort -V | tail -n 1)" = "$own" ]; then
    echo "$tag is not newer than $own."
    say failed-update
    return
  fi
  if ! get --output /tmp/install.sh "$ADDRESS/releases/download/$tag/install.sh"; then
    say network
    return
  fi
  had_pages=
  ! has_pages || had_pages=yes
  code=0
  sh /tmp/install.sh --no-start --release "$tag" || code=$?
  if [ $code = 0 ] && keeps_running; then
    rm -f $TRYING $WORD && sync -f $LIB && renew_own_files
  elif is_stopping; then
    : # the new version cannot help it; the next start of the board goes back
  elif [ -e $TRYING ]; then
    go_back
  elif [ $code = 3 ]; then
    say terminal
  else
    say failed-update
  fi
}

get() {
  curl --fail --silent --show-error --location --proto =https \
    --connect-timeout 20 --speed-limit 1 --speed-time 60 --retry 3 "$@"
}

# Starts the new version, watches it for a minute and wants its pages in the end.
keeps_running() {
  systemctl daemon-reload && systemctl restart inkberry || return 1 # otherwise the old one still runs
  for _ in 1 2 3 4 5 6 7 8 9 10 11 12; do
    sleep 5
    systemctl --quiet is-active inkberry || return 1
  done
  [ -z "$had_pages" ] || has_pages
}

# On some boards they have another port.
has_pages() {
  curl --silent --max-time 10 --output /dev/null http://127.0.0.1:8080/
}

# Each step can be repeated, so the power may go in between.
go_back() {
  echo "Going back to the version before."
  if rm -f "${LIB:?}"/*.next && restore && systemctl daemon-reload && systemctl restart inkberry; then
    rm -f $TRYING # the last step: without it nobody goes on
    sync -f $LIB
    say back
  else
    say failed-update
  fi
}

# Only renames: the card may be full.
restore() {
  [ -e $LIB/inkberry.old ] || return 0 # it is back already
  [ ! -e $LIB/inkberry.service.old ] || mv -f $LIB/inkberry.service.old $UNITS/inkberry.service || return
  # Before the exchange both are one file, which mv refuses.
  cmp -s $LIB/inkberry.old $LIB/inkberry || mv -f $LIB/inkberry.old $LIB/inkberry || return
  sync -f $LIB
}

# This script and its units, which the installer has laid beside the old ones.
renew_own_files() {
  for file in "$LIB"/*.next; do
    [ -e "$file" ] || return
    name=${file##*/} name=${name%.next}
    case $name in *.service | *.path) put_unit "$file" "$name" || return ;; esac
    mv -f "$file" "$LIB/$name" || return
  done
  sync -f $LIB
  systemctl daemon-reload
}

# Puts the file $1 in place as the unit $2.
put_unit() {
  cp "$1" "$UNITS/$2.new" && sync "$UNITS/$2.new" && mv "$UNITS/$2.new" "$UNITS/$2"
}

# A trial that the power has cut is not repeated: perhaps the new version hangs the whole board.
after_start() {
  if ! lock; then
    return # an installation is running, which ends a trial too
  elif [ ! -e $TRYING ]; then
    renew_own_files
  elif [ -e $LIB/inkberry.old ]; then
    go_back
  else
    rm -f $TRYING # the version before is back already
  fi
}

# After each run, also if it was killed or took too long: no wish may seem to be under way for ever.
ended() {
  read -r wish 2>/dev/null <$WORD || return 0
  case $wish in
    off | restart | update) ! is_stopping || return 0 ;;
    *) return 0 ;;
  esac
  if [ "$wish" = update ] && [ -e $TRYING ] && lock; then
    go_back
  else
    refuse "failed-$wish"
  fi
}

is_stopping() { [ "$(systemctl is-system-running)" = stopping ]; }

refuse() {
  say "$1"
  rm -rf "${WISHES:?}/$wish"
}

say() {
  echo "$1" >$WORD.new
  mv $WORD.new $WORD
}

main "$@"
