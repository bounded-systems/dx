# dx CLI PATH Integration Specification

This document specifies dx CLI subcommands for viewing PATH audit logs, checking compliance, and troubleshooting PATH issues.

## Overview

The PATH guard system generates comprehensive NDJSON logs that need user-friendly CLI access. The dx binary should provide intuitive commands to view, analyze, and troubleshoot PATH enforcement.

## Proposed Commands

### `dx check path`

**Purpose**: Validate current PATH compliance and show status

```bash
# Basic compliance check
$ dx check path
✅ PATH compliant: /Users/bobby/.dx/bin:/bin:/sbin
✅ PATH guard system: Active
✅ ZDOTDIR configured: /Users/bobby/.dx/zdotdir
✅ Logging active: 127 events in ~/.dx/logs/zsh-path.ndjson

# Verbose output with recent activity
$ dx check path --verbose
✅ PATH compliant: /Users/bobby/.dx/bin:/bin:/sbin
✅ PATH guard system: Active
   - Library: ~/.dx/lib/dx-path-guard.zsh
   - ZDOTDIR: ~/.dx/zdotdir (5 managed files)
   - System snitch: /etc/zshenv.dx-snitch (active)
✅ Recent activity (last 5 events):
   2025-08-28T22:30:15Z [user.zshenv] mismatch → enforce
   2025-08-28T22:30:15Z [zdotdir.zshenv] ok
   2025-08-28T22:30:15Z [zdotdir.zprofile] ok
   2025-08-28T22:30:15Z [zdotdir.zshrc] ok

# Exit codes: 0=compliant, 1=non-compliant, 2=system error
```

### `dx audit path`

**Purpose**: View and analyze PATH audit logs

```bash
# Recent activity summary
$ dx audit path
📊 PATH Audit Summary (last 24 hours)
   Total events: 42
   Enforcement actions: 3
   Shell startups: 21
   
🔍 Recent violations (last 3):
   2025-08-28T18:15:32Z [user.zshenv] 
     Before: /usr/local/bin:/Users/bobby/.dx/bin:/bin:/sbin
     After:  /Users/bobby/.dx/bin:/bin:/sbin
     
   2025-08-28T16:42:18Z [zdotdir.zprofile]
     Before: /opt/homebrew/bin:/Users/bobby/.dx/bin:/bin:/sbin  
     After:  /Users/bobby/.dx/bin:/bin:/sbin

# Show raw NDJSON logs
$ dx audit path --raw
{"ts":"1724871932.123","stage":"user.zshenv","event":"enforce","pid":12345...}
{"ts":"1724871932.124","stage":"zdotdir.zshenv","event":"ok","pid":12345...}

# Filter by time window
$ dx audit path --since="1 hour ago"
$ dx audit path --since="2025-08-28T18:00:00Z"

# Filter by event type
$ dx audit path --event=mismatch
$ dx audit path --event=enforce

# Show violations only
$ dx audit path --violations-only
🚨 PATH Violations Found:
   2025-08-28T18:15:32Z [user.zshenv] /usr/local/bin added to front
   2025-08-28T16:42:18Z [zdotdir.zprofile] /opt/homebrew/bin added to front
   
💡 Suggestion: Check for Homebrew or other tools modifying PATH
```

### `dx path diff`

**Purpose**: Show PATH evolution during shell startup

```bash
# Show PATH changes during last shell startup
$ dx path diff
📈 PATH Evolution (PID 45321, started 2025-08-28T22:30:15Z):

/etc/zshenv → user.zshenv:
  - /usr/local/bin
  - /opt/homebrew/bin
  - /Library/TeX/texbin
  ✓ Enforced to: /Users/bobby/.dx/bin:/bin:/sbin

user.zshenv → zdotdir.zshenv:
  ✓ No changes (already compliant)
  
zdotdir.zshenv → zdotdir.zprofile:
  ✓ No changes (already compliant)
  
zdotdir.zprofile → zdotdir.zshrc:
  ✓ No changes (already compliant)

# Compare specific stages
$ dx path diff --from=/etc/zshenv --to=user.zshenv
$ dx path diff --show-foreign
```

### `dx path trace`

**Purpose**: Real-time PATH monitoring for debugging

```bash
# Monitor PATH changes in real-time
$ dx path trace
🔍 Monitoring PATH changes (Ctrl+C to stop)...
2025-08-28T22:35:12Z [PID 45432] /etc/zshenv entered
  PATH: /usr/local/bin:/opt/homebrew/bin:/Users/bobby/.dx/bin:/bin:/sbin
2025-08-28T22:35:12Z [PID 45432] user.zshenv mismatch detected
  Before: /usr/local/bin:/opt/homebrew/bin:/Users/bobby/.dx/bin:/bin:/sbin
  After:  /Users/bobby/.dx/bin:/bin:/sbin
2025-08-28T22:35:12Z [PID 45432] zdotdir.zshenv ok

# Trace specific shell startup
$ dx path trace --shell="zsh -lc 'dx --version'"
```

### `dx path doctor`

**Purpose**: Diagnose PATH-related issues and suggest fixes

```bash
# Full PATH health check
$ dx doctor path
🏥 PATH System Health Check

✅ Core System:
   ✓ dx binary: ~/.dx/bin/dx (v0.1.0)
   ✓ PATH guard library: ~/.dx/lib/dx-path-guard.zsh
   ✓ ZDOTDIR: ~/.dx/zdotdir (5 files)
   ✓ System snitch: /etc/zshenv.dx-snitch

⚠️  Recent Issues:
   ! 3 PATH violations in last hour
   ! System keeps adding /usr/local/bin

💡 Recommendations:
   1. Check for Homebrew shell integration in dotfiles
   2. Disable /etc/profile.d scripts that modify PATH
   3. Consider DX_PATH_STRICT_TTY_WARN=1 for warnings

🔧 Quick fixes:
   dx path reset     # Reset PATH to strict policy
   dx path clean     # Remove foreign directories

# Check specific issues
$ dx doctor path --issue=homebrew
$ dx doctor path --issue=nix-daemon
```

### `dx path reset`

**Purpose**: Immediately enforce strict PATH policy

```bash
# Reset PATH in current shell
$ dx path reset
✅ PATH reset to: /Users/bobby/.dx/bin:/bin:/sbin

# Reset and show what was removed
$ dx path reset --show-removed
❌ Removed from PATH:
   - /usr/local/bin (Homebrew)
   - /opt/homebrew/bin (Homebrew)
   - /Library/TeX/texbin (TeX Live)
✅ PATH reset to: /Users/bobby/.dx/bin:/bin:/sbin

# Reset with explanation
$ dx path reset --explain
🔄 Resetting PATH to dx policy...
   Policy: Only ~/.dx/bin:/bin:/sbin allowed
   Reason: Ensures deterministic, reproducible environment
   Impact: Removes non-essential tool directories
✅ PATH reset complete
```

### `dx path status`

**Purpose**: Quick PATH status overview

```bash
# Brief status
$ dx path status
PATH: /Users/bobby/.dx/bin:/bin:/sbin ✅
Guard: Active, 3 violations today ⚠️
Logs: ~/.dx/logs/zsh-path.ndjson (2.1 KB)

# Detailed status
$ dx path status --details
📊 PATH Status Report
   Current PATH: /Users/bobby/.dx/bin:/bin:/sbin ✅
   Policy: Strict enforcement enabled
   Guard system: Active (last check: 2s ago)
   ZDOTDIR: ~/.dx/zdotdir (managed)
   
📈 Activity (24h):
   Shell startups: 42
   Policy violations: 3
   Enforcement actions: 3
   
🗂️  Logs:
   Location: ~/.dx/logs/zsh-path.ndjson
   Size: 2.1 KB (127 events)
   Oldest: 2025-08-27T22:30:15Z
```

## Implementation Notes

### NDJSON Log Parsing

The dx binary should include efficient NDJSON parsing for:
- Time-based filtering (`--since`, `--until`)
- Event type filtering (`--event=mismatch|enforce|ok`)
- Process tracking (group events by PID/shell session)
- Violation detection and analysis

### Integration with Existing Commands

These PATH commands should integrate with existing dx functionality:
- `dx check host --component path` - Include PATH compliance
- `dx doctor` - Include PATH system health
- `dx env` - Show PATH status in environment reports

### Configuration

PATH commands should respect PATH guard environment variables:
- `DX_EXPECTED_PATH` - Policy to check against
- `DX_SNITCH_LOGFILE` - Log file location
- `DX_PATH_ENFORCE` - Whether enforcement is active

### Shell Integration

For commands that affect the current shell (like `dx path reset`), provide:
- Shell function wrappers for immediate effect
- Eval-able output: `eval "$(dx path reset --eval)"`
- Clear instructions for applying changes

### Output Formats

Support multiple output formats:
- Human-readable (default)
- JSON (`--json`) for scripting
- CSV (`--csv`) for spreadsheet analysis
- Raw NDJSON (`--raw`) for advanced processing

## Example Workflows

### Daily PATH Monitoring
```bash
# Morning check
dx path status

# If violations detected
dx audit path --violations-only
dx path doctor
```

### Debugging PATH Issues
```bash
# Something's wrong with my shell startup
dx path trace --shell="zsh -l"
dx path diff --show-foreign
dx doctor path
```

### Development/Testing
```bash
# Test PATH enforcement
export PATH="/usr/local/bin:$PATH"  # Contaminate PATH
dx path status                      # Should show non-compliant
dx path reset                       # Fix immediately
```

### System Administration
```bash
# Audit PATH compliance across time
dx audit path --since="1 week ago" --violations-only
dx path status --json > path-report.json
```

This CLI integration makes the PATH guard system much more user-friendly and provides powerful tools for understanding and maintaining PATH compliance.
