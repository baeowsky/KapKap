# KapKap 💧

Lekkie przypomnienie o kroplach do oczu dla Windows 10/11. Napisane w Ruście,
jeden plik `.exe` (poniżej 1 MB), bez sieci.

- codziennie o wybranej godzinie gra delikatny dzwonek, **dopóki nie potwierdzisz**,
- miga na pasku zadań i pokazuje okno bez zabierania fokusu,
- regulacja godziny i głośności,
- historia przyjęć i podgląd ostatnich 7 dni,
- start razem z Windows, jasny i ciemny motyw.

## Instalacja

Pobierz `KapKap-Setup.exe` z [Releases](https://github.com/baeowsky/KapKap/releases/latest)
i uruchom. Instaluje się tylko dla Twojego konta (`%LOCALAPPDATA%\\Programs\\KapKap`),
bez uprawnień administratora. Odinstalujesz go w Ustawieniach Windows → Aplikacje.

Plik nie jest podpisany cyfrowo, więc Windows SmartScreen może pokazać ostrzeżenie
(„Więcej informacji” → „Uruchom mimo to”).

## Budowanie

```powershell
cargo build --release
```

Uruchom `target\release\kapkap.exe` (najlepiej po skopiowaniu w stałe miejsce).
Przy pierwszym starcie program sam włącza autostart; można go wyłączyć w oknie.
Po przeniesieniu pliku wyłącz i włącz autostart ponownie.

Przycisk X chowa program do zasobnika przy zegarze, gdzie dalej działa (kliknij
kroplę, żeby otworzyć; prawy przycisk daje menu). Podczas alarmu X tylko
minimalizuje, żeby pasek zadań dalej migał. Do wyłączenia służy „Zakończ”.

## Dane

Ustawienia i historia zostają lokalnie w `%APPDATA%\KapKap`.

Dzwonek słychać tylko, gdy komputer jest włączony i nie jest wyciszony, więc
program nie zastępuje zaleceń lekarza ani np. alarmu w telefonie.

## Licencja

MIT
