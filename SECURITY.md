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
- **A plugin does only what stands on its page.** Before you install one by somebody else, the page names every site and every device at home that it asks and what it learns of you. A device at home needs a tick of its own. An update that wants more has to be allowed, and nothing updates by itself.
- **Pages and scripts of plugins are shut in.** They run in a short process of their own, with limits on time and memory. On a Raspberry Pi with a 64-bit system the kernel keeps this process from files, the network and other programs. The program for the old Zero W has no such filter, but it runs no scripts.
- **Data from outside is not trusted.** What Inkberry fetches is limited in size, comes only from the sites that the plugin names, and without encryption only from devices at home. A site cannot lead a request into your home or to the board itself. Of an archive with a plugin only files with known names are taken, and no path in it is ever written.
- **The service of the installer** runs without root. It can write only to its own folder and reach only the devices of the panel.

## What it does not protect

- **Traffic at home is not encrypted.** Whoever listens in your Wi-Fi can read what is sent and take over a sign-in.
- **Whoever is signed in can change everything.**
- **What you allow a plugin, it has.** A site that it asks learns when it is asked, the internet address of your home and the settings in the address, also a key that you have typed there. The site can change what it sends, and a picture can say what is not true or show a code that leads elsewhere. If you do not like a plugin, delete it.
- **The list "More plugins" is no promise.** People have read each version in it, and can have missed something. A link or a file from elsewhere nobody has read.
- **On other computers nothing shuts a plugin in**, such as a Mac on which you try one. The pages say so there.
- **A plugin that somebody copies to the board by hand** counts as allowed, without a question.
- **Other programs on the same board** can get the sign-in when you open them in the same browser.
- **The memory card is not encrypted.** Whoever has it has the calendar links and all settings.
- **The checksum of a download** finds damage, not a forgery: it comes from the same page as the file.

[docs/phone.md](docs/phone.md#what-to-know-about-safety) says more about the pages, and whom the board asks. What stands in this list is known. A way around what is protected is a hole: please report it.
