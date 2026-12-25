<?php
// Read source as tokens only. Never execute the legacy application or include its configuration.
if ($argc < 2 || !is_dir($argv[1].'/dashboard')) {
    fwrite(STDERR, "Usage: php scripts/ems2-input-index.php EMS2_ROOT [previous-index.json]\n");
    exit(2);
}
$before = isset($argv[2]) ? json_decode(file_get_contents($argv[2]), true, 512, JSON_THROW_ON_ERROR) : [];
$root = rtrim($argv[1], '/');
$index = [];
foreach (['dashboard','public','actions','ajax','api'] as $dir) {
    foreach (glob("$root/$dir/*.php") as $path) {
        $key = "$dir/".basename($path);
        $code = file_get_contents($path);
        $hash = hash('sha256', $code);
        if (($before[$key]['sha256'] ?? '') === $hash) continue;
        $fields = $actions = $html = [];
        $tokens = array_values(array_filter(token_get_all($code), static fn($t) =>
            !is_array($t) || !in_array($t[0], [T_WHITESPACE,T_COMMENT,T_DOC_COMMENT], true)));
        foreach ($tokens as $i => $t) {
            if (!is_array($t)) continue;
            if ($t[0] === T_INLINE_HTML) $html[] = $t[1];
            if ($t[0] !== T_VARIABLE || !in_array($t[1], ['$_GET','$_POST','$_FILES','$_REQUEST'], true)) continue;
            if (($tokens[$i+1] ?? null) !== '[' || ($tokens[$i+2][0] ?? null) !== T_CONSTANT_ENCAPSED_STRING) continue;
            $name = trim($tokens[$i+2][1], "'\"");
            if (preg_match('/^[a-zA-Z_]\w*$/D', $name)) $fields[$name] = true;
        }
        preg_match_all('~<(?:input|select|textarea|button)\b[^>]*>~i', implode(' ', $html), $tags);
        foreach ($tags[0] as $tag) {
            if (!preg_match('~\sname=["\x27]([a-zA-Z_]\w*)(?:\[|["\x27])~i', $tag, $match)) continue;
            $fields[$match[1]] = true;
            if ($match[1] === 'action' && preg_match('~\svalue=["\x27]([a-zA-Z_]\w*)["\x27]~i', $tag, $a)) $actions[$a[1]] = true;
        }
        unset($fields['csrf_token'], $fields['_token']);
        ksort($fields);
        ksort($actions);
        $index[$key] = ['sha256'=>$hash, 'fields'=>array_keys($fields), 'actions'=>array_keys($actions)];
    }
}
echo json_encode($index, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR), "\n";
