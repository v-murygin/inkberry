# Home Assistant

The states of up to eight devices or sensors from your own Home Assistant. A plugin for [Inkberry](../../README.md), and an example with a secret and several requests at once.

![Five rows: the living room, humidity, a coffee machine, power and the garden, each with its state](picture.png)

## Install

On the pages of your Inkberry, open **Plugins** and paste the address of this page under **From a link or a file**.

## What it asks

It asks only the address that you type, which is your Home Assistant, every 5 minutes. It gets your access token.

## What you can set

- **Address:** where your Home Assistant is, such as `http://homeassistant.local:8123`.
- **Access token:** a long-lived access token. You make one in Home Assistant on your profile page. Whoever has it can do with your Home Assistant all that you can, so make one for Inkberry alone.
- **Entities:** their names with commas between them, such as `sensor.living_room, switch.coffee`.

A state that is unknown or unavailable shows as "–".

## Licence

MIT, see [LICENSE](LICENSE).
