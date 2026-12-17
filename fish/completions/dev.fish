complete -c dev -f
complete -c dev -n '__fish_is_first_arg' -a '(__fish_complete_directories)'
complete -c dev -n '__fish_is_first_arg' -l pick -d 'Find a project'
complete -c dev -n '__fish_is_first_arg' -l sessions -d 'Switch sessions'
complete -c dev -n '__fish_is_first_arg' -l refresh -d 'Refresh the project list'
complete -c dev -n '__fish_is_first_arg' -l guide -d 'Read the workflow guide'
complete -c dev -n '__fish_is_first_arg' -s h -l help -d 'Show usage'
