# Translate Inkberry

English is the main language. The person who sets the panel up chooses another one on the phone, first in the setup and later under **Settings, Language**. That choice holds for the panel, the phone pages and every plugin.

All but English and Russian have not been read yet by somebody who speaks them every day, so corrections are very welcome.

You need no Rust. To improve a text, change it where it stands and open a pull request. To see it first, [set up](../CONTRIBUTING.md#set-up) the project.

## Where the texts are

| Folder | What it holds |
|---|---|
| `locales/` | weather, events, directions of the wind, the refresh button |
| `crates/inkberry/own/*/locales/` | Home and the notices on the panel |
| `crates/inkberry/pages/locales/*/` | the phone pages |
| `plugins/*/locales/` | the built-in plugins |
| `locales/cldr/` and `crates/inkberry/pages/locales/countries/` | dates, numbers, units and lists, and the names of countries. `tools/cldr` writes them from Unicode's [CLDR](https://cldr.unicode.org/); do not edit them |

All other plugins are in [inkberry-plugins](https://github.com/v-murygin/inkberry-plugins), each with its own `locales/`. Correct their texts there.

Each folder has one file for each language, called by its code: `en.json`, `pt-BR.json`, `zh-Hans.json`.

## Add a language

1. Run `tools/cldr sv` for Swedish. It needs Python and the internet.
2. Copy every `en.json` of the first four folders to `sv.json` and translate the copies.
3. Run `cargo test -p inkberry-core --test languages`. It names every text that is missing, too much or empty, wrong placeholders and missing plural forms.
4. When it passes, add the language to the list at the top of `crates/inkberry/src/languages.rs`, in the order of the codes. From then on it is offered to everybody, so do this last. If a file is missing, the program does not build.
5. Run `python tools/fonts check` as described in that file. It names letters that our fonts lack.
6. Look at the result and run `./verify`.

## See the result

```sh
cargo run -p inkberry -- dev weather                       # choose the language on the page
cargo run -p inkberry -- render weather --out pictures     # also today, calendar, photos, tasks, note, home and notice
cargo run -p inkberry -- run /tmp/inkberry --virtual       # the phone pages, without a panel
```

Look at 800×480, 480×800 and the small panel, in all three looks. A text must not be cut, and no word may be broken in the middle. If the space does not suffice, look for a shorter word first.

## How to write

- `{{name}}` stands for a value. Move it to where your language wants it, and leave its name as it is. `{{link}}` is where the words of a link go.
- Say what the English text says, not its words. Short beats exact: a label has the space of one button.
- Calm and plain, as to a neighbour. No "please", no "oops", no exclamation marks, no technical words. Where a language has two forms of "you", take the one that a good device for the home uses there, and keep to it everywhere.
- The quotation marks, dashes and spaces of your language: “ ”, „ “, « ». Chinese has full-width punctuation.
- Upper and lower case as your language writes a sentence, not Like An English Title.
- Quote Google, Apple and Outlook as their own pages in your language write it.
- [pages.md](pages.md#sentences) has the rules for the sentences on the phone.
- Somebody who speaks the language every day should read all of it.

## Plural forms

A text with a number has one entry for each form that the language has:

| Languages | Forms |
|---|---|
| English, German, Dutch, Turkish | `_one`, `_other` |
| Spanish, French, Italian, Portuguese | `_one`, `_many` (1,000,000), `_other` |
| Polish, Russian | `_one` (1), `_few` (2 to 4), `_many` (5 and more), `_other` (fractions) |
| Chinese | `_other` |

Russian `_one` is also 21 and 31, and in French it is also 0. [Unicode](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html) lists all languages.

## Words with one translation

Fill in the column of your language first and then use these words everywhere. The panel is never called a screen or a display.

| English | Meaning | de | es | fr | it | nl | pl | pt-BR | ru | tr | zh-Hans |
|---|---|---|---|---|---|---|---|---|---|---|---|
| panel | the device on the wall that shows the picture; not a control panel | Panel | panel | panneau | pannello | paneel | panel | painel | панель | panel | 看板 |
| frame | what is around the panel, with the buttons and the light | Rahmen | marco | cadre | cornice | frame | ramka | moldura | рамка | çerçeve | 边框 |
| button | a key on the frame; on the pages also what one taps | Taste | botón | bouton | pulsante | knop | przycisk | botão | кнопка | düğme | 按钮 |
| light | the small lamp on the frame that answers a press | Lämpchen | luz | voyant | spia | lampje | lampka | luz | лампочка | ışık | 指示灯 |
| plugin | one thing that the panel can show, like Weather or Calendar | Plugin | plugin | plugin | plugin | plug-in | wtyczka | plugin | плагин | eklenti | 插件 |
| picture | what the panel draws; never a photo | Bild | imagen | image | immagine | afbeelding | obraz | imagem | картинка | resim | 画面 |
| photo | what somebody took with a camera and added | Foto | foto | photo | foto | foto | zdjęcie | foto | снимок; Фото | fotoğraf | 照片 |
| look | one of the three designs of a plugin | Stil | aspecto | style | stile | stijl | wygląd | visual | оформление | görünüm | 样式 |
| Colour fields, Tear-off calendar, Departure board | the names of the looks; the board is that of a railway station | Farbflächen, Abreißkalender, Abfahrtstafel | Campos de color, Calendario de hojas, Tablero de salidas | Aplats de couleur, Éphéméride, Tableau des départs | Campi di colore, Calendario a strappo, Tabellone partenze | Kleurvlakken, Scheurkalender, Vertrekbord | Kolorowe pola, Kalendarz zdzierak, Tablica odjazdów | Campos de cor, Folhinha, Quadro de partidas | Цветные поля, Отрывной календарь, Табло | Renkli alanlar, Yapraklı takvim, Kalkış panosu | 色块、手撕日历、车站时刻牌 |
| schedule | which plugin is on the panel at which time; not a list of appointments | Zeitplan | programación | programme | programma | schema | plan | programação | расписание | program | 时间表 |
| hours | from when until when a plugin is shown; not a number of hours | Zeiten | horario | horaires | orari | tijden | godziny | horário | часы | saatler | 时段 |
| take turns | plugins or photos follow each other, every few minutes | sich abwechseln | turnarse | se relayer, à tour de rôle | alternarsi, a turno | elkaar afwisselen | na zmianę | revezar | по очереди | sırayla göstermek | 轮流显示 |
| the schedule goes on | it was interrupted and continues | es geht nach Zeitplan weiter | sigue la programación | le programme reprend | il programma riprende | het schema gaat verder | wraca plan | a programação continua | продолжится расписание | program devam eder | 恢复按时间表显示 |
| leave out today | until midnight; the plugin comes back tomorrow | heute auslassen | omitir hoy | masquer aujourd’hui | saltare per oggi | vandaag overslaan | pomiń dziś | pular hoje | не показывать сегодня | bugün gösterme | 今天不显示 |
| take out of the schedule | until somebody puts it back; the plugin is not deleted | aus dem Zeitplan nehmen | quitar de la programación | retirer du programme | togliere dal programma | uit het schema halen | wyjmij z planu | tirar da programação | убрать из расписания | programdan çıkar | 移出时间表 |
| Show it for 10 minutes | on the panel, now; then the schedule goes on | 10 Minuten lang zeigen | Mostrarlo 10 minutos | Afficher pendant 10 minutes | Mostra per 10 minuti | 10 minuten tonen | Pokaż na 10 minut | Mostrar por 10 minutos | Показать на 10 минут | 10 dakika göster | 显示10分钟 |
| The panel is drawing | it is making a new picture, which takes some seconds | Das Panel zeichnet | El panel está dibujando | Le panneau dessine | Il pannello sta disegnando | Het paneel tekent | Panel rysuje | O painel está desenhando | Панель рисует | Panel çiziyor | 看板正在绘制 |
| place | the town for the weather and the time | Ort | lugar | lieu | luogo | plaats | miejsce | local | место | konum | 地点 |
| calendar | a list of events that is connected by a link, a sign-in or a file; Calendar is the plugin that shows it | Kalender | calendario | calendrier; “agenda” only in the steps for Google | calendario | agenda | kalendarz; Kalendarz | calendário; “agenda” only in the steps for Google | календарь; Календарь | takvim; Takvim | 日历 |
| event | one entry of a calendar | Termin | evento | événement | evento | afspraak | wydarzenie | evento | событие | etkinlik | 日程 |
| busy | an event whose title is hidden | Beschäftigt | ocupado | occupé | occupato | Bezet | zajęte | ocupado | занято | meşgul | 忙碌 |
| link | the address of a calendar or of a plugin's page | Link | enlace | lien | link | link | link | link | ссылка | bağlantı | 链接 |
| connect, disconnect | a calendar | verbinden, trennen | conectar, desconectar | connecter, déconnecter | collegare, scollegare | koppelen, ontkoppelen | podłącz, odłącz | conectar, desconectar | подключить, отключить | bağla, kaldır | 连接、断开 |
| password | of a service with calendars; an app password is one that a service makes for a single app | Passwort | contraseña | mot de passe | password | wachtwoord | hasło | senha | пароль | parola | 密码 |
| public holidays, school holidays | the days off of a country, and the weeks without school | Feiertage, Schulferien | días festivos, vacaciones escolares | jours fériés, vacances scolaires | festività, vacanze scolastiche | feestdagen, schoolvakanties | święta, ferie szkolne | feriados, férias escolares | праздники, школьные каникулы | tatiller, okul tatilleri | 节假日、学校假期 |
| note | a few words for those at home; Note is the plugin | Notiz | nota | petit mot | biglietto | briefje | notatka; Notatka | recado | записка; Записка | not; Not | 留言 |
| Got it | the button that takes a note from the panel: "I have read it" | Gelesen | Entendido | J’ai lu | Ho letto | Gelezen | Rozumiem | Entendi | Прочитано | Okudum | 知道了 |
| task | one thing to do on the list of Tasks | Aufgabe | tarea | tâche | attività | taak | zadanie | tarefa | дело; Задачи | görev | 待办 |
| tick off | to mark a task as done | abhaken | marcar como hecha | cocher | spuntare | afvinken | odhacz | marcar como feita | отметить | işaretle | 勾选完成 |
| put off | to move the first task to the end of the list | aufschieben | posponer | reporter | rimandare | uitstellen | odłóż | adiar | отложить | ertele | 推后 |
| nail | the picture on a page hangs on a drawn nail | Nagel | clavo | clou | chiodo | spijker | gwóźdź | prego | гвоздь | çivi | 钉子 |
| fill the panel, whole | a photo without white edges but cut, or all of it with white edges | Panel füllen, ganz | llenar el panel, entera | remplir le panneau, entière | riempire il pannello, intera | paneel vullen, geheel | wypełnij panel, w całości | preencher o painel, inteira | во всю панель, целиком | paneli doldur, tamamı | 铺满看板、完整 |
| settings | | Einstellungen | ajustes | réglages; “paramètres” only for Google and Outlook | impostazioni | instellingen | ustawienia | ajustes | настройки | ayarlar | 设置 |
| language, units | units: °C and km/h, or °F and mph | Sprache, Einheiten | idioma, unidades | langue, unités | lingua, unità | taal, eenheden | język, jednostki | idioma, unidades | язык, единицы | dil, birimler | 语言、单位 |
| hold | to keep a button pressed for about a second | gedrückt halten | mantener presionado | maintenir (enfoncé) | tenere premuto | ingedrukt houden | przytrzymaj | segurar | подержать | basılı tut | 按住 |
| code | the eight digits on the panel, or the square that a camera reads | Code | código | code | codice | code | kod | código | код | kod | 登录码；二维码 |
| sign in, sign out | a phone or computer, with the code | anmelden, abmelden | iniciar sesión, cerrar sesión | se connecter, se déconnecter | accedere, uscire | inloggen, uitloggen | zaloguj się, wyloguj się | entrar, sair | войти, выйти | giriş yap, çıkış yap | 登录、退出登录 |
| let in | to allow one more phone to change things | zulassen | dar acceso | autoriser | autorizzare | toelaten | wpuść | dar acesso | впустить | izin ver | 允许登录 |
| set up, setup | the steps before the first picture | einrichten, Einrichtung | configurar, configuración | configurer, configuration | configurare, configurazione | instellen, het instellen | skonfiguruj, konfiguracja | configurar, configuração | настроить, настройка | kur, kurulum | 设置、初始设置 |
| problem | something does not work, and the page says what to do | Problem | problema | problème | problema | probleem | problem | problema | неполадка | sorun | 问题 |
| sample | a picture with invented data | Beispiel | ejemplo | exemple | esempio | voorbeeld | przykład | exemplo | пример | örnek | 示例 |
| save, undo, cancel | undo takes back what is not saved yet; cancel closes a question | speichern, rückgängig, abbrechen | guardar, deshacer, cancelar | enregistrer, annuler, annuler | salvare, annullare, annullare | opslaan, herstellen, annuleren | zapisz, cofnij, anuluj | salvar, desfazer, cancelar | сохранить, вернуть, отмена | kaydet, geri al, vazgeç | 保存、撤销、取消 |
| add, delete, remove | a plugin, a photo or a task is deleted; a phone is removed | hinzufügen, löschen, entfernen | añadir, eliminar, quitar | ajouter, supprimer, retirer | aggiungere, eliminare, rimuovere | toevoegen, verwijderen, verwijderen | dodaj, usuń, usuń | adicionar, excluir, remover | добавить, удалить, убрать | ekle, sil, kaldır | 添加、删除、移除 |
| install | to add a plugin by somebody else to the panel | installieren | instalar | installer | installare | installeren | zainstaluj | instalar | установить | yükle | 安装 |
| update | to put a new version in the place of the old one | aktualisieren | actualizar | mettre à jour | aggiornare | bijwerken | zaktualizuj | atualizar | обновить | güncelle | 更新 |
| version | the state of a plugin, with a number | Version | versión | version | versione | versie | wersja | versão | версия | sürüm | 版本 |
| file | a ZIP file with a plugin in it, or an exported calendar | Datei | archivo | fichier | file | bestand | plik | arquivo | файл | dosya | 文件 |
| From a link or a file | the part of the page where one adds such a plugin | Per Link oder Datei | Desde un enlace o un archivo | Depuis un lien ou un fichier | Da un link o da un file | Via link of bestand | Z linku lub pliku | De um link ou arquivo | По ссылке или из файла | Bağlantıdan veya dosyadan | 通过链接或文件安装 |
| More plugins | the list of the plugins in the store | Weitere Plugins | Más plugins | D’autres plugins | Altri plugin | Meer plug-ins | Więcej wtyczek | Mais plugins | Другие плагины | Diğer eklentiler | 更多插件 |
| author | who has written the plugin | Autor | autor; “Creado por” before the name | auteur; “Créé par” before the name | autore; “Creato da” before the name | maker | autor | autor; “Criado por” before the name | автор | yazar; “Hazırlayan” before the name | 作者 |
| the makers of Inkberry | who keeps the list | die Macher von Inkberry | los creadores de Inkberry | les créateurs d’Inkberry | i creatori di Inkberry | de makers van Inkberry | twórcy Inkberry | os criadores do Inkberry | создатели Inkberry | Inkberry geliştiricileri | Inkberry的开发者 |
| look through | to read a plugin before it gets into the list; it does not promise that the plugin is safe | durchsehen | revisar | examiner | esaminare | bekijken | przejrzeć | examinar | просмотреть | gözden geçirmek | 查看 |
| advise against | the makers warn of a plugin | abraten von | desaconsejar | déconseiller | sconsigliare | afraden | odradzać | desaconselhar | не советовать | kullanılmamasını önermek | 不建议使用 |
| site | who is asked on the internet | Website | sitio | site | sito | website | strona | site | сайт | site | 网站 |
| device | a thing in the network at home, such as an inverter or a lamp | Gerät | dispositivo | appareil | dispositivo | apparaat | urządzenie | dispositivo | устройство | cihaz | 设备 |
| shut in | a plugin cannot reach anything that is not named | abschotten | aislar | isoler | isolare | afschermen | izolować | isolar | изолировать | yalıtmak | 隔离 |
| small program | the script of a plugin | kleines Programm | pequeño programa | petit programme | piccolo programma | programmaatje | mały program | pequeno programa | небольшая программа | küçük yazılım; “program” is the schedule | 小型程序 |
| allow | to let a plugin do more, or reach a device | erlauben | permitir | autoriser | consentire | toestaan | zezwól | permitir | разрешить | izin ver | 允许 |
| board | the Raspberry Pi behind the panel; not the railway board of a look | Platine | placa | carte | scheda | bordje | płytka | placa | плата | kart | 主板 |
| memory card | where the board keeps everything | Speicherkarte | tarjeta de memoria | carte mémoire | scheda di memoria | geheugenkaart | karta pamięci | cartão de memória | карта памяти | hafıza kartı | 存储卡 |
| Calendar, Weather, News, Work, Finance, Travel, Sport, Entertainment, Photos, Smart home, Other | the categories of the list, one familiar word each as in an app store | Kalender, Wetter, Nachrichten, Arbeit, Finanzen, Reisen, Sport, Unterhaltung, Fotos, Smart Home, Sonstiges | Calendario, Clima, Noticias, Trabajo, Finanzas, Viajes, Deportes, Entretenimiento, Fotos, Casa inteligente, Otros | Calendrier, Météo, Actualités, Travail, Finance, Voyages, Sport, Divertissement, Photos, Maison connectée, Autres | Calendario, Meteo, Notizie, Lavoro, Finanza, Viaggi, Sport, Intrattenimento, Foto, Casa intelligente, Altro | Agenda, Weer, Nieuws, Werk, Financiën, Reizen, Sport, Entertainment, Foto’s, Smart home, Overig | Kalendarz, Pogoda, Wiadomości, Praca, Finanse, Podróże, Sport, Rozrywka, Zdjęcia, Inteligentny dom, Inne | Calendário, Clima, Notícias, Trabalho, Finanças, Viagens, Esportes, Entretenimento, Fotos, Casa inteligente, Outros | Календарь, Погода, Новости, Работа, Финансы, Поездки, Спорт, Развлечения, Фото, Умный дом, Другое | Takvim, Hava durumu, Haberler, İş, Finans, Seyahat, Spor, Eğlence, Fotoğraflar, Akıllı ev, Diğer | 日历、天气、新闻、工作、财务、旅行、体育、娱乐、照片、智能家居、其他 |

## Languages that need more than texts

| Language | What is missing |
|---|---|
| Greek | letters in the fonts of the phone pages; on the panel Inter stands in for two of the three looks |
| Japanese | a font with kana and the Japanese forms of the signs, about as large as the Chinese one (4.4 MB) |
| Korean | a font with Hangul, and line breaks between words only |
| Arabic | a font, joined letters, and every page and layout from right to left |
| Hindi | a font with Devanagari and its joined signs, and taller lines |
