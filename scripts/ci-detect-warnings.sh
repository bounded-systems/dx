#!/usr/bin/env bash
# Belt-and-suspenders warning detection for CI
# Detects any "warning:" patterns in build logs and fails the build
#
# Usage: 
#   nix build .#dx --print-build-logs 2>&1 | tee build.log
#   ./scripts/ci-detect-warnings.sh build.log
#
# Or pipe directly:
#   nix build .#dx --print-build-logs 2>&1 | ./scripts/ci-detect-warnings.sh

set -euo pipefail

# Configuration
WARNING_PATTERNS=(
    '^warning:'
    '[[:space:]]warning:'
    'trace: warning:'
    'warning[[:space:]]*:'
    'Warning:'
    'WARNING:'
)

# No allowlist patterns - zero tolerance for warnings
ALLOW_PATTERNS=()

# Colors for output
RED='\033[0;31m'
YELLOW='\033[1;33m'
GREEN='\033[0;32m'
NC='\033[0m' # No Color

# Function to check if a line matches any allow pattern
is_allowed() {
    local line="$1"
    for pattern in "${ALLOW_PATTERNS[@]}"; do
        if [[ "$line" =~ $pattern ]]; then
            return 0
        fi
    done
    return 1
}

# Function to detect warnings in input
detect_warnings() {
    local input_source="$1"
    local warnings_found=0
    local total_warnings=0
    local allowed_warnings=0
    
    echo -e "${YELLOW}🔍 Scanning for warnings in build logs...${NC}"
    
    # Create temporary files for processing
    local all_warnings=$(mktemp)
    local forbidden_warnings=$(mktemp)
    
    # Clean up temp files on exit
    trap "rm -f '$all_warnings' '$forbidden_warnings'" EXIT
    
    # Extract all warning lines
    if [[ "$input_source" == "-" ]]; then
        # Read from stdin
        cat | grep -E "$(IFS='|'; echo "${WARNING_PATTERNS[*]}")" | sort -u > "$all_warnings" || true
    else
        # Read from file  
        grep -E "$(IFS='|'; echo "${WARNING_PATTERNS[*]}")" "$input_source" | sort -u > "$all_warnings" || true
    fi
    
    # Count total warnings
    total_warnings=$(wc -l < "$all_warnings")
    
    if [[ $total_warnings -eq 0 ]]; then
        echo -e "${GREEN}✅ No warnings detected in build logs${NC}"
        return 0
    fi
    
    echo -e "${YELLOW}📊 Found $total_warnings warning line(s) total${NC}"
    
    # Filter out allowed warnings
    while IFS= read -r line; do
        if ! is_allowed "$line"; then
            echo "$line" >> "$forbidden_warnings"
            warnings_found=1
        else
            ((allowed_warnings++))
        fi
    done < "$all_warnings"
    
    echo -e "${YELLOW}📋 Allowed warnings: $allowed_warnings${NC}"
    
    local forbidden_count
    forbidden_count=$(wc -l < "$forbidden_warnings" 2>/dev/null || echo "0")
    
    if [[ $warnings_found -eq 1 && $forbidden_count -gt 0 ]]; then
        echo -e "${RED}❌ FORBIDDEN WARNINGS DETECTED ($forbidden_count):${NC}"
        echo
        
        # Show each forbidden warning with context
        local line_num=1
        while IFS= read -r line; do
            echo -e "${RED}  $line_num. $line${NC}"
            ((line_num++))
        done < "$forbidden_warnings"
        
        echo
        echo -e "${RED}🚨 BUILD FAILED: Warnings detected in build logs${NC}"
        echo -e "${YELLOW}💡 Either fix the warnings or add them to ALLOW_PATTERNS if appropriate${NC}"
        return 2
    else
        echo -e "${GREEN}✅ All warnings are explicitly allowed${NC}"
        return 0
    fi
}

# Main execution
main() {
    if [[ $# -eq 0 ]]; then
        # Read from stdin
        detect_warnings "-"
    else
        # Read from file
        local log_file="$1"
        if [[ ! -f "$log_file" ]]; then
            echo -e "${RED}❌ Error: Log file '$log_file' not found${NC}" >&2
            exit 1
        fi
        detect_warnings "$log_file"
    fi
}

# Usage information
if [[ "${1:-}" == "--help" || "${1:-}" == "-h" ]]; then
    echo "CI Warning Detection Script"
    echo
    echo "Usage:"
    echo "  $0 [LOG_FILE]          # Scan log file for warnings"
    echo "  command | $0           # Scan command output via pipe"
    echo "  $0 --help              # Show this help"
    echo
    echo "Exit codes:"
    echo "  0 - No forbidden warnings found"
    echo "  1 - Script error"  
    echo "  2 - Forbidden warnings detected"
    echo
    echo "Examples:"
    echo "  nix build .#dx 2>&1 | $0"
    echo "  cargo build 2>&1 | tee build.log && $0 build.log"
    echo "  dx run shell -- cargo clippy 2>&1 | $0"
    exit 0
fi

main "$@"
