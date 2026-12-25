"""Evaluate PHP page guards separately from the links emitted by the sidebar."""
import json
from pathlib import Path
import subprocess


def dashboard_denied(root, user, page):
    # A PHP redirect terminates the process before the final marker.
    probe = """
    require $argv[1].'/config/helpers.php';
    $_SESSION['user_rh']=json_decode($argv[2],true,512,JSON_THROW_ON_ERROR);
    ems_enforce_dashboard_page_access($_SESSION['user_rh']['division'], $argv[3]);
    $user = $_SESSION['user_rh'];
    $page = $argv[3];
    $role = $user['role'];
    if ($page === 'announcement_manage.php') {
        require_once $argv[1].'/config/announcement.php';
        if (!ems_announcement_can_manage($user)) exit;
    }
    if ($page === 'document_manage.php') {
        require_once $argv[1].'/config/document_library.php';
        if (!ems_document_can_open_manage_page($user)) exit;
    }
    if ($page === 'tracking_cuti_resign.php' && !can_approve_cuti_resign($role)) exit;
    if ($page === 'blacklist_names.php') ems_require_division_access(['General Affair']);
    if ($page === 'regulasi_farmasi.php' && ems_normalize_position($user['position']) === 'trainee') exit;
    // Additional guards live in the page scripts, which would otherwise open a database.
    if (ems_is_staff_role($role) && in_array($page, [
        'event_manage.php', 'blacklist_names.php', 'manage_users.php', 'validasi.php',
        'restaurant_settings.php', 'regulasi_medis.php', 'regulasi_farmasi.php',
        'persyaratan_jabatan.php', 'review_pengajuan_jabatan.php',
        'training_group_generator.php', 'farmasi_billing_audit.php', 'input_dokumen_medis.php',
        'candidates.php', 'assistant_manager_candidates.php'
    ], true)) exit;
    echo 'allowed';
    """
    result = subprocess.check_output(
        ['php', '-r', probe, str(Path(root).resolve()), json.dumps(user), page], text=True
    )
    if result not in ('allowed', ''):
        raise RuntimeError('Unexpected output from PHP page guard')
    return result == ''
