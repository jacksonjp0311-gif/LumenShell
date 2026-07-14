# LumenShell assets

Official icon pack for LumenShell — *Light through the geometry*.

| File | Use |
|------|-----|
| `lumenshell-icon.png` | Docs, Linux `.desktop`, web |
| `lumenshell-icon.ico` | Windows shortcuts & installers |
| `lumenshell-icon.jpg` | Source / archive |

These files are **embedded** into the `lumen` binary (`include_bytes!`) so `lumen install` works without the repo present.

## Install desktop icon

```powershell
# From a built binary
lumen install

# Or full Windows setup script
.\scripts\install.ps1
```

This copies the icon to `%USERPROFILE%\.lumenshell\` and creates a **LumenShell** shortcut on your Desktop.

## For redistributors

- Prefer **ICO** on Windows (multi-resolution).
- Prefer **PNG** on Linux/macOS.
- Keep the dark field + cyan/gold prism motif for brand consistency.
