#!/bin/sh
# Started through a link: writes its number and its environment beside the link, answers with the
# file there, if any, and does not end.
echo $$ >"$0.pid"
env >"$0.env"
cat "$0.reply" 2>/dev/null
exec sleep 30
