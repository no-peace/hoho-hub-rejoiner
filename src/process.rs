/// Parse Android `ps` output and require the primary process name.
///
/// Only the NAME/CMD/ARGS column is considered, in that order. Matching is
/// exact: secondary processes such as `package:network` do not establish that
/// the application's main process is alive.
pub(crate) fn process_list_contains(output: &str, package: &str) -> bool {
    if package.is_empty() {
        return false;
    }
    let mut lines = output.lines().filter(|line| !line.trim().is_empty());
    let header: Vec<&str> = lines
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    let name_column = header
        .iter()
        .position(|column| column.eq_ignore_ascii_case("NAME"))
        .or_else(|| {
            header
                .iter()
                .position(|column| column.eq_ignore_ascii_case("CMD"))
        })
        .or_else(|| {
            header
                .iter()
                .position(|column| column.eq_ignore_ascii_case("ARGS"))
        })
        .unwrap_or_else(|| header.len().saturating_sub(1));
    let state_column = header
        .iter()
        .position(|column| column.eq_ignore_ascii_case("S") || column.eq_ignore_ascii_case("STAT"));

    lines.any(|line| {
        let columns: Vec<&str> = line.split_whitespace().collect();
        if let Some(state_idx) = state_column {
            if let Some(state) = columns.get(state_idx) {
                if state
                    .chars()
                    .next()
                    .is_some_and(|ch| matches!(ch, 'Z' | 'z' | 'X' | 'x'))
                {
                    return false;
                }
            }
        }
        columns
            .get(name_column)
            .is_some_and(|column| column.rsplit('/').next().unwrap_or(column) == package)
    })
}

#[cfg(test)]
mod tests {
    use super::process_list_contains;

    #[test]
    fn matches_primary_process_in_name_column_only() {
        let output = "USER PID NAME ARGS\nu0_a60 100 com.roblox.client com.roblox.client\nu0_a60 101 com.example.other com.roblox.client\n";
        assert!(process_list_contains(output, "com.roblox.client"));
    }

    #[test]
    fn ignores_zombie_and_dead_processes() {
        let zombie =
            "USER PID PPID VSZ RSS WCHAN ADDR S NAME\nu0_a60 100 1 0 0 0 0 Z com.roblox.client\n";
        let dead = "USER PID PPID VSZ RSS WCHAN ADDR STAT NAME\nu0_a60 101 1 0 0 0 0 X com.roblox.client\n";
        let alive = "USER PID PPID VSZ RSS WCHAN ADDR S NAME\nu0_a60 102 1 1000 500 0 0 S com.roblox.client\n";
        assert!(!process_list_contains(zombie, "com.roblox.client"));
        assert!(!process_list_contains(dead, "com.roblox.client"));
        assert!(process_list_contains(alive, "com.roblox.client"));
    }

    #[test]
    fn ignores_secondary_processes_and_package_prefix_collisions() {
        let secondary =
            "USER PID NAME ARGS\nu0_a60 101 com.roblox.client:network com.roblox.client:network\n";
        let prefix = "USER PID NAME ARGS\nu0_a60 102 com.roblox.client2 com.roblox.client2\n";
        assert!(!process_list_contains(secondary, "com.roblox.client"));
        assert!(!process_list_contains(prefix, "com.roblox.client"));
    }

    #[test]
    fn ignores_package_names_found_only_in_arguments() {
        let output = "USER PID NAME ARGS\nu0_a60 103 com.example.other com.roblox.client\n";
        assert!(!process_list_contains(output, "com.roblox.client"));
    }

    #[test]
    fn supports_cmd_header_and_path_prefixed_process_names() {
        let output = "USER PID CMD\nu0_a60 104 /system/bin/com.roblox.client\n";
        assert!(process_list_contains(output, "com.roblox.client"));
    }
}
