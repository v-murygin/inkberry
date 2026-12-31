# Plugins

A plugin is a folder. It says what data it needs and how its page looks; Inkberry fetches the data, draws the page and handles the buttons. Most plugins are HTML and CSS with a small manifest and no code. A short script in JavaScript or Python can ask any web service, also with a key. You can write and try one on a Mac or Linux, without a Raspberry Pi and without a panel.

## Write one

- **By yourself:** [your first plugin](first-plugin.md), step by step
- **With an AI assistant:** [install the skill](assistants.md) and say what you want to see
- **From an example:**

  | | |
  |---|---|
  | [countdown](../../examples/countdown/) | no data |
  | [launches](../../examples/launches/) | a source with an address, and two views |
  | [feed](../../examples/feed/) | a script that reads the feed that the user names |
  | [space](../../examples/space/) | a script with a key, and a picture from the network |
  | [home-assistant](../../examples/home-assistant/) | a script that asks a device at home |
  | [departures](../../examples/departures/) | a script in Python with two requests in a row |

To look something up:

- [Reference](reference.md): the manifest, data, the page, texts, scripts
- [Ask a web service](web.md): keys, several requests, pictures, devices at home, each with an example
- [Themes](themes.md): the three looks, with every part, colour and icon
- [Design for e-ink](first-plugin.md#design-for-e-ink): what is easy to read on a wall
- [What `check` finds](first-plugin.md#what-check-finds-and-what-it-does-not): its messages, and what to do

## Share it

| You want to | Do this |
|---|---|
| try it on your own panel | [drop it as a ZIP file](share.md#put-it-on-the-board) on the page **Plugins** |
| give it to anybody | push it to a public repository on GitHub, GitLab or Codeberg and [send the link](share.md#give-it-to-others) |
| have it in "More plugins", which every Inkberry shows | [fill in the form](https://github.com/v-murygin/inkberry/issues/new?template=plugin.yml) with that link. [What happens then](share.md#into-the-list-more-plugins) |

Your plugin stays in your repository, and you need nobody's permission to share its link.

## Install one

On the phone or the computer, open **Plugins** of your panel. "More plugins" is the list; **From a link or a file** takes everything else. Before you install a plugin, the page says which sites it asks and what it may read.
