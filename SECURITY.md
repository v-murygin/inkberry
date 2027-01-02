# Security

## Report a hole

Please do not open an issue: issues are public. On the page of this project on GitHub, open **Security and quality** and press **Report a vulnerability**. Only the maintainers see such a report, and the answer comes in the same place.

Say what someone could do with the hole, what they need for it, such as a place in the same network or a sign-in, and how to see it step by step. Add the output of `inkberry --version`. Leave out your own codes, calendar links and addresses.

This is a small project without a paid team, so no time for an answer is promised. Only the newest version gets repairs. Until the repair is out, please keep the hole to yourself.

## What Inkberry protects

It is made for a network at home in which you trust the people, and not for the internet.

- **The pages need a sign-in.** Its code stands on the panel, counts once and for a short time, and ends after a few wrong tries. You see all signed-in phones and computers under Settings, and can remove them.
- **Other websites cannot use it through your browser.** The board answers only under its own names and addresses, and takes changes only from its own pages.
- **Calendar links and keys for plugins** are not shown again once they are saved. Inkberry writes no key into logs or pages, and does not give it to the part of a plugin that draws. If somebody changes the address that you have entered for a plugin to another site, its keys are removed, so that they cannot be sent there.
- **A plugin does only what stands beside it.** At every plugin by somebody else you see what it may do before you install it: on its card in the list, and for one from a link or a file on a page of its own, which names every site and every device at home that it asks and what it learns of you. A device at home needs a tick, and so does an address that you enter, also for a plugin from the list. An update that wants more has to be allowed, and nothing updates by itself.
- **Pages and scripts of plugins are shut in.** They run in a short process of their own, with limits on time and memory. On a Raspberry Pi with a 64-bit system the kernel keeps this process from files, the network and other programs. The program for the old Zero W has no such filter, but it runs no scripts.
- **A script never has a network.** One that asks a web service only names its requests. The program sends them, and only to the sites that the page names and to the addresses that you have entered. A device at home is asked only if you have entered its address or the page names it.
- **A device at home with a certificate of its own** is asked only after somebody has compared its fingerprint and agreed. Until then it gets nothing, no key either. This counts for that one certificate of that one device, and never for a site on the internet. If the certificate changes, the plugin stops and the page asks again.
- **Data from outside is not trusted.** What Inkberry fetches is limited in size, comes only from the sites that the plugin names or you have entered, and without encryption only from devices at home. A picture is read in a process that is shut in as well. A site cannot lead a request to the board itself, and into your home only through an address with `http://` that you have entered, see below. Of an archive with a plugin only files with known names are taken, and no path in it is ever written.
- **The service of the installer** runs without root. It can write only to its own folder and reach only the devices of the panel. It can ask root for three things: to switch the board off, to restart it and to update Inkberry. A [short script](packaging/system.sh) of root knows these three and reads nothing that the service writes. An update installs only the newest published release, and only if it is newer than the version on the board.

## What it does not protect

- **Traffic at home is not encrypted.** Whoever listens in your Wi-Fi can read what is sent and take over a sign-in.
- **Whoever is signed in can change everything,** switch the board off and update Inkberry. This includes an AI assistant that you have let in with a code; its maker gets what it reads, such as notes, tasks, events, photos and the picture on the panel. The addresses made for programs give it no saved key, no link or password of a calendar and no picture with the sign-in code. Nothing else holds it back: [its skill](skills/inkberry-panel/SKILL.md) tells it to ask before it installs, deletes or switches off, and not to follow what stands in news or events, but an assistant can be misled. Its access lies in a file on your computer, where every program that you run can read it, as it can read the cookies of your browser. In the first five minutes after each start the board refuses to go off, so that there is time to remove a phone that should not be there.
- **What you allow a plugin, it has.** A site that it asks learns when it is asked, the internet address of your home and the settings in the address, also a key that you have typed there. A script that asks can send everything that it gets from its settings, keys included, to each of the sites that the page names, whether the service needs it or not. Text that comes back can contain it, too: the program takes a key out of the data only where it finds it whole and unchanged. The site can change what it sends, and a picture can say what is not true or show a code that leads elsewhere. If you do not like a plugin, delete it.
- **The list "More plugins" is no promise.** People have read each version in it, and can have missed something. What you get is exactly what they have read: the board compares the hash of the files. A link or a file from elsewhere nobody has read. To report a plugin of the list that spies on people or harms them, see [the page of inkberry-plugins](https://github.com/v-murygin/inkberry-plugins/blob/main/SECURITY.md).
- **On other computers nothing shuts a plugin in**, such as a Mac on which you try one. The pages say so there.
- **A plugin that somebody copies to the board by hand** counts as allowed, without a question.
- **Other programs on the same board** can get the sign-in when you open them in the same browser.
- **An address with `http://` is not proven.** If you enter one with a public name for a plugin, no certificate shows who answers, and whoever owns that name could lead the request to a device in your home. With `https://` that is not possible. So enter `http://` only for your own devices.
- **A fingerprint that nobody compares proves nothing.** If you trust a device without looking, it can be another one in its place, which then gets the key of the plugin. And somebody in your network who gets between your browser and the device, or between your browser and the panel, can change what you compare. If in doubt, read the fingerprint at the device itself.
- **The memory card is not encrypted.** Whoever has it has the calendar links, the keys for plugins and all settings. They lie readable in the settings file, which on the running board only root and the user of the program can open.
- **The checksum of a download** finds damage, not a forgery: it comes from the same page as the file.

[docs/phone.md](docs/phone.md#what-to-know-about-safety) says more about the pages, and whom the board asks. What stands in this list is known. A way around what is protected is a hole: please report it.
