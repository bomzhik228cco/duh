function duh --description 'Fix the last command with AI'
    set -l last_status $status
    if contains -- "$argv[1]" init -h --help -V --version
        command duh $argv
        return
    end

    set -l last
    for c in $history[1..25]
        if not string match -qr '^\s*duh(\s|$)' -- $c
            set last $c
            break
        end
    end

    # The binary talks to you on stderr/tty and prints only the accepted fix on stdout.
    set -l fix (command duh --cmd="$last" --status=$last_status $argv | string collect)
    if test -n "$fix"
        history append -- $fix >/dev/null 2>&1
        eval $fix
    end
end
