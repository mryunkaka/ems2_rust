<?php
$root=realpath($argv[1] ?? '') ?: throw new RuntimeException('Source root required');
require $root.'/config/helpers.php';
$_SESSION['user_rh']=json_decode($argv[2],true,512,JSON_THROW_ON_ERROR);
$_SERVER['PHP_SELF']='/dashboard/index.php';
$_SERVER['REQUEST_URI']='/dashboard/index.php';
$source=file_get_contents($root.'/partials/sidebar.php');
$source=substr($source,5,strpos($source,'function sidebarBuildUnitSwitchUrl')-5);
$source=str_replace('__DIR__',var_export($root.'/partials',true),$source);
eval($source);
require_once $root.'/config/forensic_private_access.php';
$u=$_SESSION['user_rh'];
if (!ems_can_access_division_menu($u['division'],'Forensic') && ems_forensic_private_can_manage_access($u)) {
    $groupedNav['Forensic'] = array_map(fn($p)=>['page'=>$p], ['forensic_medics.php','forensic_medical_records_list.php','forensic_private_patients.php','forensic_visum_results.php','forensic_archive.php']);
}
$pages=[];
foreach ($groupedNav as $items) foreach ($items as $item) $pages[]=$item['page'];
echo json_encode(array_values(array_unique($pages)),JSON_THROW_ON_ERROR);
