---
id: 4710c6668047df5013d2
title: "Synchronizacja i kopie zapasowe"
order: 60
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

NoteCraft nie ma własnej usługi synchronizacji ani konta użytkownika. Notatnik to po prostu folder
z niewielkimi plikami, więc umieść swój folder z notatnikami tam, gdzie już zagląda Twoje narzędzie
do synchronizacji: OneDrive, Dropbox, Dysk Google, iCloud Drive, Syncthing, udział sieciowy albo
repozytorium git. Żadne z nich nie musi rozumieć formatu NoteCraft; wystarczy, że kopiuje pliki.

## Dlaczego to działa

- **Jeden plik na stronę.** Edycja strony nadpisuje jeden niewielki plik, więc dwa urządzenia
  rzadko modyfikują te same bajty.
- **Zapis atomowy.** Strona jest najpierw zapisywana do pliku tymczasowego, a dopiero potem
  zastępuje stary plik przez zmianę nazwy, dzięki czemu program synchronizujący nigdy nie zobaczy
  częściowo zapisanej strony.
- **Krótkie, bezpieczne nazwy.** Nazwy folderów mają co najwyżej 64 znaki, ścieżki co najwyżej
  255 znaków, a aplikacja nigdy nie zapisuje nazw odrzucanych przez system Windows.
- **Kopie konfliktowe są wykrywane.** Jeśli narzędzie do synchronizacji pozostawi obok strony
  kopię z konfliktem, narzędzie sprawdzające zgłosi ten fakt: wybierz **Plik**, a następnie
  **Sprawdź**, albo uruchom `notecraft-cli check` w terminalu.

## Kopia zapasowa

Kopia zapasowa to po prostu kopia folderu. Nie ma niczego więcej do eksportowania.

## Historia strony

Otwórz kartę **Historia**, a następnie **Wersje strony**, aby przejrzeć i przywrócić zapisane
kopie tej strony. Aby odzyskać usuniętą stronę, sekcję lub grupę sekcji, otwórz **Historia**,
a następnie **Kosz notatnika**. Narzędzia te działają na tym urządzeniu i nie zastępują osobnej
kopii zapasowej notatnika.

## Czego aplikacja nie robi

NoteCraft nie scala automatycznie dwóch wersji tej samej strony. Jeśli narzędzie do synchronizacji
utworzy kopię konfliktową, sam decydujesz, którą wersję zachować.

Dalej: [Dopasuj do siebie](../make-it-yours/).

*Ta strona została przetłumaczona przez model sztucznej inteligencji. Poprawki są mile widziane.*
