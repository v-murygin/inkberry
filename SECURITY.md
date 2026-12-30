# Security

## Report a hole

Please do not open an issue: issues are public. On the page of this project on GitHub, open **Security and quality** and press **Report a vulnerability**. Only the maintainers see such a report, and the answer comes in the same place.

Say what someone could do with the hole, what they need for it, such as a place in the same network or a sign-in, and how to see it step by step. Add the output of `inkberry --version`. Leave out your own codes, calendar links and addresses.

This is a small project without a paid team, so no time for an answer is promised. Only the newest version gets repairs. Until the repair is out, please keep the hole to yourself.

## What Inkberry protects

It is made for a network at home in which you trust the people, and not for the internet.

- **The pages need a sign-in.** Its code stands on the panel, counts once and for a short time, and ends after a few wrong tries. You see all signed-in phones and computers under Settings, and can remove them.
- **Other websites cannot use it through your browser.** The board answers only under its own names and addresses, and takes changes only from its own pages.
- **Calendar links** are not shown again once they are saved.
- **Data from outside is not trusted.** Pages and scripts of plugins run in a short process of their own, with limits on time and memory. What Inkberry fetches is limited in size, comes only from the sites that the plugin names, and without encryption only from devices at home.
- **The service of the installer** runs without root. It can write only to its own folder and reach only the devices of the panel.

## What it does not protect

- **Traffic at home is not encrypted.** Whoever listens in your Wi-Fi can read what is sent and take over a sign-in.
- **Whoever is signed in can change everything.**
- **Plugins are not confined.** A plugin can read every site and every device at home that its manifest names, and send your settings there. Use only plugins that you trust.
- **Other programs on the same board** can get the sign-in when you open them in the same browser.
- **The memory card is not encrypted.** Whoever has it has the calendar links and all settings.
- **The checksum of a download** finds damage, not a forgery: it comes from the same page as the file.

[docs/phone.md](docs/phone.md#what-to-know-about-safety) says more about the pages, and whom the board asks. What stands in this list is known. A way around what is protected is a hole: please report it.
