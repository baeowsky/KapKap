# KapKap 💧

Lekkie przypomnienie o kroplach do oczu dla Windows 10/11. Napisane w Ruście,
jeden plik `.exe` (ok. 200 KB), bez instalatora, bez sieci.

- codziennie o wybranej godzinie gra delikatny dzwonek, **dopóki nie potwierdzisz**,
- miga na pasku zadań i pokazuje okno bez zabierania fokusu,
- regulacja godziny i głośności,
- historia przyjęć i podgląd ostatnich 7 dni,
- start razem z Windows, jasny i ciemny motyw.

## Budowanie

```powershell
cargo build --release
```

Uruchom `target\release\kapkap.exe` (najlepiej po skopiowaniu w stałe miejsce).
Przy pierwszym starcie program sam włącza autostart; można go wyłączyć w oknie.
Po przeniesieniu pliku wyłącz i włącz autostart ponownie.

Przycisk X tylko minimalizuje okno. Do wyłączenia programu służy „Zakończ”.

## Dane

Ustawienia i historia zostają lokalnie w `%APPDATA%\KapKap`.

Dzwonek słychać tylko, gdy komputer jest włączony i nie jest wyciszony, więc
program nie zastępuje zaleceń lekarza ani np. alarmu w telefonie.

## Licencja

MIT
