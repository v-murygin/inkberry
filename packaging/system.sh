#!/bin/sh
# Does as root what the program may ask for. inkberry-system.path starts it as soon as the program
# has left a file with one of these two names. Their content does not count and is never read.
set -u

WISHES=/run/inkberry      # the program can put anything there
WORD=/run/inkberry-system # what has become of the last wish, for the program
PAUSE=600                 # seconds after the start of the board: time to sign a stolen phone out

main() {
  umask 022
  case ${1-} in
    ended) ended ;;
    *)
      for wish in off restart; do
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

carry_out() {
  exec 9>/run/inkberry.lock
  if ! flock --nonblock 9; then # an installation is running
    refuse "failed-$wish"
  elif ! [ "$(cut -d . -f 1 /proc/uptime)" -ge $PAUSE ]; then
    refuse early
  else
    say "$wish"
    rm -r "${WISHES:?}/$wish" || return # the program has just taken it back
    sleep 5                             # the answer has to reach the phone
    case $wish in
      off) systemctl poweroff ;;
      restart) systemctl reboot ;;
    esac && sleep 30 # the end of the system ends this
  fi
}

# After each run, also if it was killed or took too long: no wish may seem to be under way for ever.
ended() {
  read -r wish 2>/dev/null <$WORD || return 0
  case $wish in
    off | restart) [ "$(systemctl is-system-running)" = stopping ] || refuse "failed-$wish" ;;
  esac
}

refuse() {
  say "$1"
  rm -rf "${WISHES:?}/$wish"
}

say() {
  echo "$1" >$WORD.new
  mv $WORD.new $WORD
}

main "$@"
