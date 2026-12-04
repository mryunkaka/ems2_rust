# EMS2 restored database schema baseline

- Engine: MySQL `8.0.46-0ubuntu0.24.04.5` (isolated local staging restore).
- Base tables: 131.
- Columns: 1614; indexes: 629; foreign keys: 103; views: 0; triggers: 0.
- This file records schema metadata only. It contains no row values, row counts, or data checksums. Row counts and per-table SHA-256 restore checksums are stored in mode-0600 local files under `/tmp/ems2-migration-staging/baseline/` and must not be published.
- Capture method: MySQL `INFORMATION_SCHEMA` after a successful restore of the provided dump into a new isolated MySQL 8.0.46 instance.

## `account_logs`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `full_name_before` | `varchar(100)` | YES | <NULL> |  |  |
| `full_name_after` | `varchar(100)` | YES | <NULL> |  |  |
| `position_before` | `varchar(100)` | YES | <NULL> |  |  |
| `position_after` | `varchar(100)` | YES | <NULL> |  |  |
| `pin_changed` | `tinyint(1)` | YES | `0` |  |  |
| `created_at` | `datetime` | YES | <NULL> |  |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `user_id` (non-unique, BTREE): `user_id`

## `account_update_logs`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int unsigned` | NO | <NULL> | auto_increment | PRI |
| `target_user_id` | `int` | NO | <NULL> |  | MUL |
| `target_name` | `varchar(100)` | NO | <NULL> |  |  |
| `editor_user_id` | `int` | YES | <NULL> |  | MUL |
| `editor_name` | `varchar(100)` | YES | <NULL> |  |  |
| `editor_role` | `varchar(100)` | YES | <NULL> |  |  |
| `action_type` | `varchar(50)` | NO | `edit` |  |  |
| `summary` | `varchar(255)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED | MUL |

Indexes:
- `idx_account_update_logs_created_at` (non-unique, BTREE): `created_at`
- `idx_account_update_logs_editor` (non-unique, BTREE): `editor_user_id`
- `idx_account_update_logs_target` (non-unique, BTREE): `target_user_id`
- `PRIMARY` (unique, BTREE): `id`

## `ai_diagnosis_reports`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `report_code` | `varchar(40)` | YES | <NULL> |  | UNI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `division_snapshot` | `varchar(60)` | YES | <NULL> |  |  |
| `anamnesis` | `text` | NO | <NULL> |  |  |
| `patient_name` | `varchar(150)` | YES | <NULL> |  |  |
| `patient_gender` | `varchar(20)` | YES | <NULL> |  |  |
| `patient_dob` | `date` | YES | <NULL> |  |  |
| `patient_citizen_id` | `varchar(50)` | YES | <NULL> |  |  |
| `result_json` | `longtext` | YES | <NULL> |  |  |
| `status` | `enum('done','error')` | NO | `done` |  |  |
| `error_message` | `text` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_ai_diagnosis_unit_created` (non-unique, BTREE): `unit_code`, `created_at`
- `idx_ai_diagnosis_user` (non-unique, BTREE): `user_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_ai_diagnosis_report_code` (unique, BTREE): `report_code`

## `ai_surgery_generation_jobs`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `job_token` | `char(36)` | NO | <NULL> |  | UNI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `division_snapshot` | `varchar(60)` | YES | <NULL> |  |  |
| `jenis_operasi_kategori` | `enum('Minor','Mayor')` | NO | `Mayor` |  |  |
| `jenis_anestesi_input` | `varchar(100)` | NO | <NULL> |  |  |
| `kompleksitas` | `enum('Mudah','Sedang','Panjang')` | NO | `Sedang` |  |  |
| `kasus_tindakan` | `text` | NO | <NULL> |  |  |
| `source_report_code` | `varchar(40)` | YES | <NULL> |  |  |
| `diagnosis_context` | `longtext` | YES | <NULL> |  |  |
| `system_prompt` | `longtext` | NO | <NULL> |  |  |
| `user_prompt` | `longtext` | NO | <NULL> |  |  |
| `outline_json` | `longtext` | YES | <NULL> |  |  |
| `status` | `enum('running','repairing','done','error')` | NO | `running` |  |  |
| `next_stage_no` | `int` | NO | `1` |  |  |
| `planned_step_count` | `smallint unsigned` | YES | <NULL> |  |  |
| `repair_indexes_json` | `text` | YES | <NULL> |  |  |
| `lock_expires_at` | `datetime` | YES | <NULL> |  |  |
| `final_plan_id` | `int` | YES | <NULL> |  |  |
| `last_error` | `text` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_ai_surgery_job_unit` (non-unique, BTREE): `unit_code`, `created_at`
- `idx_ai_surgery_job_user_status` (non-unique, BTREE): `user_id`, `status`, `updated_at`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_ai_surgery_job_token` (unique, BTREE): `job_token`

## `ai_surgery_generation_provider_slots`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `slot_id` | `tinyint unsigned` | NO | <NULL> |  | PRI |
| `job_id` | `bigint unsigned` | YES | <NULL> |  |  |
| `lock_token` | `char(36)` | YES | <NULL> |  |  |
| `expires_at` | `datetime` | YES | <NULL> |  | MUL |

Indexes:
- `idx_ai_surgery_provider_slot_expiry` (non-unique, BTREE): `expires_at`
- `PRIMARY` (unique, BTREE): `slot_id`

## `ai_surgery_generation_stages`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `job_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `stage_no` | `int` | NO | <NULL> |  |  |
| `attempt_no` | `smallint unsigned` | NO | `1` |  |  |
| `stage_type` | `varchar(20)` | NO | <NULL> |  |  |
| `status` | `enum('done','error')` | NO | <NULL> |  |  |
| `result_json` | `longtext` | YES | <NULL> |  |  |
| `validation_errors_json` | `longtext` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_ai_surgery_stage_job` (non-unique, BTREE): `job_id`, `stage_no`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_ai_surgery_job_stage_attempt` (unique, BTREE): `job_id`, `stage_no`, `attempt_no`

Foreign keys:
- `fk_ai_surgery_stage_job`: `job_id` → `ai_surgery_generation_jobs`.`id`

## `ai_surgery_plans`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `division_snapshot` | `varchar(60)` | YES | <NULL> |  |  |
| `jenis_operasi_kategori` | `enum('Minor','Mayor')` | NO | `Mayor` |  |  |
| `jenis_anestesi_input` | `varchar(100)` | NO | <NULL> |  |  |
| `kompleksitas` | `enum('Mudah','Sedang','Panjang')` | NO | `Sedang` |  |  |
| `kasus_tindakan` | `text` | NO | <NULL> |  |  |
| `source_report_code` | `varchar(40)` | YES | <NULL> |  |  |
| `result_json` | `longtext` | YES | <NULL> |  |  |
| `status` | `enum('done','error')` | NO | `done` |  |  |
| `error_message` | `text` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_ai_surgery_unit_created` (non-unique, BTREE): `unit_code`, `created_at`
- `idx_ai_surgery_user` (non-unique, BTREE): `user_id`
- `PRIMARY` (unique, BTREE): `id`

## `ai_test_results`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `applicant_id` | `int` | NO | <NULL> |  |  |
| `answers_json` | `longtext` | NO | <NULL> |  |  |
| `duration_seconds` | `int` | YES | <NULL> |  |  |
| `score_total` | `int` | YES | <NULL> |  |  |
| `consistency_score` | `int` | YES | <NULL> |  |  |
| `focus_score` | `int` | YES | <NULL> |  |  |
| `honesty_score` | `int` | YES | `0` |  |  |
| `attitude_score` | `int` | YES | <NULL> |  |  |
| `loyalty_score` | `int` | YES | <NULL> |  |  |
| `social_score` | `int` | YES | <NULL> |  |  |
| `risk_flags` | `text` | YES | <NULL> |  |  |
| `personality_summary` | `text` | YES | <NULL> |  |  |
| `decision` | `enum('recommended','consider','not_recommended')` | YES | <NULL> |  |  |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`

## `announcement_dismissals`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `announcement_id` | `int` | NO | <NULL> |  | MUL |
| `user_id` | `int` | NO | <NULL> |  |  |
| `dismissed_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `uniq_announcement_dismissal` (unique, BTREE): `announcement_id`, `user_id`

## `announcements`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `title` | `varchar(255)` | NO | <NULL> |  |  |
| `message` | `text` | NO | <NULL> |  |  |
| `target_type` | `enum('scope','user')` | NO | `scope` |  |  |
| `target_scope` | `varchar(60)` | YES | <NULL> |  |  |
| `target_user_id` | `int` | YES | <NULL> |  |  |
| `target_user_name_snapshot` | `varchar(150)` | YES | <NULL> |  |  |
| `frequency` | `enum('once','every_login','every_visit')` | NO | `once` |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  |  |
| `created_by` | `int` | YES | <NULL> |  |  |
| `created_by_name_snapshot` | `varchar(150)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_announcements_unit_active` (non-unique, BTREE): `unit_code`, `is_active`
- `PRIMARY` (unique, BTREE): `id`

## `api_tokens`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `token` | `varchar(64)` | NO | <NULL> |  | UNI |
| `name` | `varchar(100)` | YES | <NULL> |  |  |
| `is_active` | `tinyint(1)` | YES | `1` |  |  |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `client_id` | `varchar(50)` | YES | <NULL> |  |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `token` (unique, BTREE): `token`

## `applicant_documents`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `applicant_id` | `int` | NO | <NULL> |  | MUL |
| `document_type` | `enum('ktp_ic','skb','sim','kta','surat_keterangan_sehat','surat_keterangan_psikolog')` | NO | <NULL> |  |  |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `is_valid` | `tinyint(1)` | YES | <NULL> |  |  |
| `validation_notes` | `text` | YES | <NULL> |  |  |
| `uploaded_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `applicant_id` (non-unique, BTREE): `applicant_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `applicant_documents_ibfk_1`: `applicant_id` → `medical_applicants`.`id`

## `applicant_final_decisions`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `applicant_id` | `int` | NO | <NULL> |  | UNI |
| `system_result` | `enum('lolos','tidak_lolos')` | NO | <NULL> |  |  |
| `overridden` | `tinyint(1)` | YES | `0` |  |  |
| `override_reason` | `text` | YES | <NULL> |  |  |
| `final_result` | `enum('lolos','tidak_lolos')` | NO | <NULL> |  |  |
| `recommended_role` | `varchar(100)` | YES | <NULL> |  |  |
| `recommended_division` | `varchar(150)` | YES | <NULL> |  |  |
| `recommended_position` | `varchar(100)` | YES | <NULL> |  |  |
| `recommended_batch` | `int` | YES | <NULL> |  |  |
| `linked_user_id` | `int` | YES | <NULL> |  | MUL |
| `decided_by` | `varchar(100)` | NO | <NULL> |  |  |
| `revised_by` | `varchar(150)` | YES | <NULL> |  |  |
| `revised_at` | `datetime` | YES | <NULL> |  |  |
| `decided_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `applicant_id` (unique, BTREE): `applicant_id`
- `idx_applicant_final_decisions_linked_user` (non-unique, BTREE): `linked_user_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `applicant_final_decisions_ibfk_1`: `applicant_id` → `medical_applicants`.`id`

## `applicant_interview_question_packs`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `applicant_id` | `int` | NO | <NULL> |  | MUL |
| `hr_id` | `int` | NO | <NULL> |  | MUL |
| `recruitment_type` | `varchar(50)` | NO | `medical_candidate` |  |  |
| `provider` | `varchar(50)` | NO | `system` |  |  |
| `model_name` | `varchar(100)` | YES | <NULL> |  |  |
| `question_pack_json` | `longtext` | NO | <NULL> |  |  |
| `generated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_interview_question_packs_applicant` (non-unique, BTREE): `applicant_id`
- `idx_interview_question_packs_hr` (non-unique, BTREE): `hr_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_applicant_hr_question_pack` (unique, BTREE): `applicant_id`, `hr_id`

## `applicant_interview_question_responses`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `applicant_id` | `int` | NO | <NULL> |  | MUL |
| `hr_id` | `int` | NO | <NULL> |  | MUL |
| `question_key` | `varchar(100)` | NO | <NULL> |  |  |
| `question_category` | `varchar(50)` | NO | <NULL> |  |  |
| `criterion_code` | `varchar(100)` | YES | <NULL> |  |  |
| `question_text` | `text` | NO | <NULL> |  |  |
| `good_answer_guide` | `text` | YES | <NULL> |  |  |
| `bad_answer_guide` | `text` | YES | <NULL> |  |  |
| `score` | `tinyint` | NO | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_iqr_applicant` (non-unique, BTREE): `applicant_id`
- `idx_iqr_hr` (non-unique, BTREE): `hr_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_interview_question_response` (unique, BTREE): `applicant_id`, `hr_id`, `question_key`

## `applicant_interview_results`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `applicant_id` | `int` | NO | <NULL> |  | UNI |
| `total_hr` | `int` | NO | <NULL> |  |  |
| `average_score` | `decimal(5,2)` | NO | <NULL> |  |  |
| `final_grade` | `enum('sangat_buruk','buruk','sedang','baik','sangat_baik')` | NO | <NULL> |  |  |
| `final_notes` | `text` | YES | <NULL> |  |  |
| `hr_notes` | `text` | YES | <NULL> |  |  |
| `ml_flags` | `text` | YES | <NULL> |  |  |
| `ml_confidence` | `decimal(5,2)` | YES | <NULL> |  |  |
| `ml_notes` | `text` | YES | <NULL> |  |  |
| `is_locked` | `tinyint(1)` | YES | `0` |  |  |
| `locked_at` | `timestamp` | YES | <NULL> |  |  |
| `calculated_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `applicant_id` (unique, BTREE): `applicant_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `applicant_interview_results_ibfk_1`: `applicant_id` → `medical_applicants`.`id`

## `applicant_interview_scores`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `applicant_id` | `int` | NO | <NULL> |  | MUL |
| `hr_id` | `int` | NO | <NULL> |  |  |
| `criteria_id` | `int` | NO | <NULL> |  | MUL |
| `score` | `tinyint` | NO | <NULL> |  |  |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `criteria_id` (non-unique, BTREE): `criteria_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_hr_candidate_criteria` (unique, BTREE): `applicant_id`, `hr_id`, `criteria_id`

Foreign keys:
- `applicant_interview_scores_ibfk_1`: `applicant_id` → `medical_applicants`.`id`
- `applicant_interview_scores_ibfk_2`: `criteria_id` → `interview_criteria`.`id`

## `bot_answer_corrections`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `conversation_id` | `int` | NO | <NULL> |  |  |
| `original_message_id` | `int` | NO | <NULL> |  | MUL |
| `question_snapshot` | `mediumtext` | NO | <NULL> |  |  |
| `wrong_answer_snapshot` | `mediumtext` | NO | <NULL> |  |  |
| `corrected_answer` | `mediumtext` | NO | <NULL> |  |  |
| `submitted_by` | `int` | NO | <NULL> |  |  |
| `submitted_by_name` | `varchar(150)` | NO | <NULL> |  |  |
| `verification_status` | `enum('pending','verified','rejected')` | NO | `pending` |  |  |
| `verification_note` | `text` | YES | <NULL> |  |  |
| `reviewed_by` | `int` | YES | <NULL> |  |  |
| `reviewed_by_name` | `varchar(150)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `reviewed_at` | `datetime` | YES | <NULL> |  |  |

Indexes:
- `idx_roxy_correction_queue` (non-unique, BTREE): `unit_code`, `verification_status`, `created_at`
- `PRIMARY` (unique, BTREE): `id`
- `uq_roxy_correction_message_user` (unique, BTREE): `original_message_id`, `submitted_by`

## `bot_conversations`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `title` | `varchar(255)` | YES | <NULL> |  |  |
| `status` | `enum('active','archived')` | NO | `active` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |
| `last_message_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_bot_conversations_unit` (non-unique, BTREE): `unit_code`
- `idx_bot_conversations_user` (non-unique, BTREE): `user_id`, `status`
- `PRIMARY` (unique, BTREE): `id`

## `bot_knowledge_base`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `category` | `varchar(100)` | YES | <NULL> |  |  |
| `title` | `varchar(255)` | NO | <NULL> |  | MUL |
| `content` | `mediumtext` | NO | <NULL> |  |  |
| `tags` | `varchar(255)` | YES | <NULL> |  |  |
| `created_by` | `int` | YES | <NULL> |  |  |
| `created_by_name_snapshot` | `varchar(150)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `ftx_bot_knowledge_base_search` (non-unique, FULLTEXT): `title`, `tags`, `content`
- `idx_bot_knowledge_base_unit` (non-unique, BTREE): `unit_code`
- `PRIMARY` (unique, BTREE): `id`

## `bot_learned_answers`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `question_hash` | `char(64)` | NO | <NULL> |  |  |
| `question_text` | `mediumtext` | NO | <NULL> |  |  |
| `answer_text` | `mediumtext` | NO | <NULL> |  |  |
| `source_correction_id` | `int` | NO | <NULL> |  | UNI |
| `times_reused` | `int` | NO | `0` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_roxy_learned_unit` (non-unique, BTREE): `unit_code`
- `PRIMARY` (unique, BTREE): `id`
- `uq_roxy_learned_source_correction` (unique, BTREE): `source_correction_id`
- `uq_roxy_learned_unit_question` (unique, BTREE): `unit_code`, `question_hash`

## `bot_messages`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `conversation_id` | `int` | NO | <NULL> |  | MUL |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `sender` | `enum('user','bot')` | NO | <NULL> |  |  |
| `content` | `mediumtext` | NO | <NULL> |  |  |
| `reply_to_message_id` | `int` | YES | <NULL> |  |  |
| `answer_source` | `enum('knowledge_base','learned_correction','free_model','gemini_personal','global_provider')` | YES | <NULL> |  |  |
| `expression_tag` | `varchar(30)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_bot_messages_conversation` (non-unique, BTREE): `conversation_id`, `created_at`
- `idx_bot_messages_user` (non-unique, BTREE): `user_id`, `created_at`
- `PRIMARY` (unique, BTREE): `id`

## `consumer_blacklist`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int unsigned` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | <NULL> |  | MUL |
| `consumer_name` | `varchar(255)` | NO | <NULL> |  |  |
| `consumer_name_key` | `varchar(255)` | NO | <NULL> |  | UNI |
| `note` | `text` | YES | <NULL> |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  | MUL |
| `created_by` | `int unsigned` | YES | <NULL> |  | MUL |
| `updated_by` | `int unsigned` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_consumer_blacklist_active` (non-unique, BTREE): `is_active`
- `idx_consumer_blacklist_created_by` (non-unique, BTREE): `created_by`
- `idx_consumer_blacklist_unit_active` (non-unique, BTREE): `unit_code`, `is_active`
- `idx_consumer_blacklist_updated_by` (non-unique, BTREE): `updated_by`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_consumer_blacklist_name` (unique, BTREE): `consumer_name_key`

## `cuti_requests`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `request_code` | `varchar(50)` | YES | <NULL> |  | UNI |
| `start_date` | `date` | NO | <NULL> |  | MUL |
| `end_date` | `date` | NO | <NULL> |  |  |
| `actual_end_date` | `date` | YES | <NULL> |  |  |
| `days_total` | `int` | NO | <NULL> |  |  |
| `actual_days_used` | `int` | YES | <NULL> |  |  |
| `reason_ic` | `text` | YES | <NULL> |  |  |
| `reason_ooc` | `text` | YES | <NULL> |  |  |
| `manager_approval_reply` | `text` | YES | <NULL> |  |  |
| `status` | `enum('pending','approved','rejected')` | NO | `pending` |  | MUL |
| `approved_by` | `int` | YES | <NULL> |  | MUL |
| `approved_at` | `datetime` | YES | <NULL> |  |  |
| `returned_to_work_at` | `datetime` | YES | <NULL> |  | MUL |
| `returned_to_work_by` | `int` | YES | <NULL> |  |  |
| `rejection_reason` | `text` | YES | <NULL> |  |  |
| `status_change_reason` | `text` | YES | <NULL> |  |  |
| `status_changed_by` | `int` | YES | <NULL> |  |  |
| `status_changed_at` | `datetime` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_approved_by` (non-unique, BTREE): `approved_by`
- `idx_cuti_requests_returned_to_work_at` (non-unique, BTREE): `returned_to_work_at`
- `idx_dates` (non-unique, BTREE): `start_date`, `end_date`
- `idx_request_code` (unique, BTREE): `request_code`
- `idx_status` (non-unique, BTREE): `status`
- `idx_user_id` (non-unique, BTREE): `user_id`
- `PRIMARY` (unique, BTREE): `id`
- `request_code` (unique, BTREE): `request_code`

Foreign keys:
- `cuti_requests_ibfk_1`: `user_id` → `user_rh`.`id`
- `cuti_requests_ibfk_2`: `approved_by` → `user_rh`.`id`

## `disciplinary_case_attachments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `case_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `file_name` | `varchar(255)` | NO | <NULL> |  |  |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `extracted_text` | `mediumtext` | YES | <NULL> |  |  |
| `extraction_status` | `enum('pending','done','unsupported','failed','manual')` | NO | `pending` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_disciplinary_case_attachments_case_id` (non-unique, BTREE): `case_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_disciplinary_case_attachments_case`: `case_id` → `disciplinary_cases`.`id`

## `disciplinary_case_items`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `case_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `indication_id` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `indication_name_snapshot` | `varchar(150)` | NO | <NULL> |  |  |
| `points_snapshot` | `int` | NO | `0` |  |  |
| `tolerance_type_snapshot` | `enum('tolerable','non_tolerable')` | NO | `tolerable` |  |  |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_disciplinary_case_items_case_id` (non-unique, BTREE): `case_id`
- `idx_disciplinary_case_items_indication_id` (non-unique, BTREE): `indication_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_disciplinary_case_items_case`: `case_id` → `disciplinary_cases`.`id`
- `fk_disciplinary_case_items_indication`: `indication_id` → `disciplinary_indications`.`id`

## `disciplinary_cases`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `case_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `subject_user_id` | `int` | NO | <NULL> |  | MUL |
| `case_name` | `varchar(150)` | NO | <NULL> |  |  |
| `case_date` | `date` | NO | <NULL> |  |  |
| `summary` | `text` | YES | <NULL> |  |  |
| `status` | `enum('open','reviewed','escalated','closed')` | NO | `open` |  |  |
| `total_points` | `int` | NO | `0` |  |  |
| `tolerable_count` | `int` | NO | `0` |  |  |
| `non_tolerable_count` | `int` | NO | `0` |  |  |
| `tolerance_summary` | `enum('tolerable','mixed','non_tolerable')` | NO | `tolerable` |  |  |
| `recommended_action` | `varchar(100)` | NO | `coaching` |  |  |
| `letter_status` | `enum('not_needed','pending','issued')` | NO | `pending` |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `reviewed_by` | `int` | YES | <NULL> |  | MUL |
| `reviewed_at` | `datetime` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_disciplinary_cases_created_by` (non-unique, BTREE): `created_by`
- `idx_disciplinary_cases_reviewed_by` (non-unique, BTREE): `reviewed_by`
- `idx_disciplinary_cases_subject_user` (non-unique, BTREE): `subject_user_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_disciplinary_cases_code` (unique, BTREE): `case_code`

Foreign keys:
- `fk_disciplinary_cases_created_by`: `created_by` → `user_rh`.`id`
- `fk_disciplinary_cases_reviewed_by`: `reviewed_by` → `user_rh`.`id`
- `fk_disciplinary_cases_subject_user`: `subject_user_id` → `user_rh`.`id`

## `disciplinary_indications`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `name` | `varchar(150)` | NO | <NULL> |  |  |
| `description` | `text` | YES | <NULL> |  |  |
| `default_points` | `int` | NO | `0` |  |  |
| `tolerance_type` | `enum('tolerable','non_tolerable')` | NO | `tolerable` |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  |  |
| `created_by` | `int` | YES | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_disciplinary_indications_created_by` (non-unique, BTREE): `created_by`
- `idx_disciplinary_indications_updated_by` (non-unique, BTREE): `updated_by`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_disciplinary_indications_code` (unique, BTREE): `code`

Foreign keys:
- `fk_disciplinary_indications_created_by`: `created_by` → `user_rh`.`id`
- `fk_disciplinary_indications_updated_by`: `updated_by` → `user_rh`.`id`

## `disciplinary_point_reduction_requests`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `subject_user_id` | `int` | NO | <NULL> |  | MUL |
| `medical_record_id` | `int` | YES | <NULL> |  | MUL |
| `related_case_id` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `reduction_type` | `varchar(100)` | NO | <NULL> |  |  |
| `reduction_points` | `int` | NO | `0` |  |  |
| `activity_date` | `date` | NO | <NULL> |  |  |
| `notes` | `text` | YES | <NULL> |  |  |
| `status` | `enum('pending','approved','rejected')` | NO | `pending` |  | MUL |
| `submitted_by` | `int` | NO | <NULL> |  | MUL |
| `reviewed_by` | `int` | YES | <NULL> |  | MUL |
| `reviewed_at` | `datetime` | YES | <NULL> |  |  |
| `review_notes` | `text` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_dpr_requests_related_case_id` (non-unique, BTREE): `related_case_id`
- `idx_dpr_requests_reviewed_by` (non-unique, BTREE): `reviewed_by`
- `idx_dpr_requests_status` (non-unique, BTREE): `status`
- `idx_dpr_requests_subject_user_id` (non-unique, BTREE): `subject_user_id`
- `idx_dpr_requests_submitted_by` (non-unique, BTREE): `submitted_by`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_dpr_requests_medical_source` (unique, BTREE): `medical_record_id`, `subject_user_id`, `reduction_type`

Foreign keys:
- `fk_dpr_requests_medical_record`: `medical_record_id` → `medical_records`.`id`
- `fk_dpr_requests_related_case`: `related_case_id` → `disciplinary_cases`.`id`
- `fk_dpr_requests_reviewed_by`: `reviewed_by` → `user_rh`.`id`
- `fk_dpr_requests_subject_user`: `subject_user_id` → `user_rh`.`id`
- `fk_dpr_requests_submitted_by`: `submitted_by` → `user_rh`.`id`

## `disciplinary_point_reductions`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `medical_record_id` | `int` | YES | <NULL> |  | MUL |
| `subject_user_id` | `int` | NO | <NULL> |  | MUL |
| `related_case_id` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `reduction_type` | `varchar(100)` | NO | <NULL> |  |  |
| `reduction_points` | `int` | NO | `0` |  |  |
| `activity_date` | `date` | NO | <NULL> |  |  |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_disciplinary_point_reductions_created_by` (non-unique, BTREE): `created_by`
- `idx_disciplinary_point_reductions_related_case_id` (non-unique, BTREE): `related_case_id`
- `idx_disciplinary_point_reductions_subject_user_id` (non-unique, BTREE): `subject_user_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_dpr_reductions_medical_source` (unique, BTREE): `medical_record_id`, `subject_user_id`, `reduction_type`

Foreign keys:
- `fk_disciplinary_point_reductions_created_by`: `created_by` → `user_rh`.`id`
- `fk_disciplinary_point_reductions_related_case`: `related_case_id` → `disciplinary_cases`.`id`
- `fk_disciplinary_point_reductions_subject_user`: `subject_user_id` → `user_rh`.`id`
- `fk_dpr_reductions_medical_record`: `medical_record_id` → `medical_records`.`id`

## `disciplinary_warning_letter_attachments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `warning_letter_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `file_name` | `varchar(255)` | NO | <NULL> |  |  |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `extracted_text` | `mediumtext` | YES | <NULL> |  |  |
| `extraction_status` | `enum('pending','done','unsupported','failed','manual')` | NO | `pending` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_disciplinary_warning_letter_attachments_letter_id` (non-unique, BTREE): `warning_letter_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_disciplinary_warning_letter_attachments_letter`: `warning_letter_id` → `disciplinary_warning_letters`.`id`

## `disciplinary_warning_letters`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `letter_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `case_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `subject_user_id` | `int` | NO | <NULL> |  | MUL |
| `letter_type` | `varchar(100)` | NO | <NULL> |  |  |
| `issued_date` | `date` | NO | <NULL> |  |  |
| `effective_date` | `date` | YES | <NULL> |  |  |
| `title` | `varchar(200)` | NO | <NULL> |  |  |
| `body_notes` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_disciplinary_warning_letters_case_id` (non-unique, BTREE): `case_id`
- `idx_disciplinary_warning_letters_created_by` (non-unique, BTREE): `created_by`
- `idx_disciplinary_warning_letters_subject_user_id` (non-unique, BTREE): `subject_user_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_disciplinary_warning_letters_code` (unique, BTREE): `letter_code`

Foreign keys:
- `fk_disciplinary_warning_letters_case`: `case_id` → `disciplinary_cases`.`id`
- `fk_disciplinary_warning_letters_created_by`: `created_by` → `user_rh`.`id`
- `fk_disciplinary_warning_letters_subject_user`: `subject_user_id` → `user_rh`.`id`

## `dispatcher_assignment_members`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `assignment_id` | `int` | NO | <NULL> |  | MUL |
| `medic_user_id` | `int` | NO | <NULL> |  | MUL |
| `medic_name_snapshot` | `varchar(100)` | YES | <NULL> |  |  |
| `medic_jabatan_snapshot` | `varchar(60)` | YES | <NULL> |  |  |
| `joined_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_dam_assignment_id` (non-unique, BTREE): `assignment_id`
- `idx_dam_medic_user_id` (non-unique, BTREE): `medic_user_id`
- `PRIMARY` (unique, BTREE): `id`

## `dispatcher_assignments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `assignment_code` | `varchar(40)` | NO | <NULL> |  | UNI |
| `status_code` | `varchar(30)` | NO | <NULL> |  | MUL |
| `status_label_custom` | `varchar(100)` | YES | <NULL> |  |  |
| `coordinate` | `varchar(100)` | YES | <NULL> |  |  |
| `location_name` | `varchar(150)` | YES | <NULL> |  |  |
| `koordinasi_note` | `text` | YES | <NULL> |  |  |
| `note` | `text` | YES | <NULL> |  |  |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `status` | `enum('active','cleared')` | NO | `active` |  | MUL |
| `started_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED | MUL |
| `cleared_at` | `datetime` | YES | <NULL> |  |  |
| `cleared_by` | `int` | YES | <NULL> |  |  |
| `cleared_by_name_snapshot` | `varchar(100)` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  |  |
| `created_by_name_snapshot` | `varchar(100)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_dispatcher_assignment_started_at` (non-unique, BTREE): `started_at`
- `idx_dispatcher_assignment_status` (non-unique, BTREE): `status`
- `idx_dispatcher_assignment_status_code` (non-unique, BTREE): `status_code`
- `idx_dispatcher_assignment_unit_status` (non-unique, BTREE): `unit_code`, `status`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_dispatcher_assignment_code` (unique, BTREE): `assignment_code`

## `dispatcher_roster`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `medic_user_id` | `int` | NO | <NULL> |  | MUL |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `medic_name_snapshot` | `varchar(100)` | YES | <NULL> |  |  |
| `added_by` | `int` | YES | <NULL> |  |  |
| `added_by_name_snapshot` | `varchar(100)` | YES | <NULL> |  |  |
| `added_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_dispatcher_roster_unit` (non-unique, BTREE): `unit_code`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_dispatcher_roster_medic_unit` (unique, BTREE): `medic_user_id`, `unit_code`

## `dispatcher_supervisors`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `user_name_snapshot` | `varchar(100)` | YES | <NULL> |  |  |
| `activated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_dispatcher_supervisor_unit` (non-unique, BTREE): `unit_code`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_dispatcher_supervisor_user_unit` (unique, BTREE): `user_id`, `unit_code`

## `document_activity_logs`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `document_id` | `int` | YES | <NULL> |  | MUL |
| `folder_id` | `int` | YES | <NULL> |  | MUL |
| `division` | `varchar(60)` | YES | <NULL> |  |  |
| `action` | `enum('uploaded','edited','replaced','moved','deleted','folder_created','folder_renamed','folder_moved','folder_deleted')` | NO | <NULL> |  |  |
| `note` | `varchar(255)` | YES | <NULL> |  |  |
| `actor_user_id` | `int` | YES | <NULL> |  |  |
| `actor_name_snapshot` | `varchar(150)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_document_activity_logs_division` (non-unique, BTREE): `unit_code`, `division`
- `idx_document_activity_logs_document` (non-unique, BTREE): `document_id`
- `idx_document_activity_logs_folder` (non-unique, BTREE): `folder_id`
- `PRIMARY` (unique, BTREE): `id`

## `document_files`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `folder_id` | `int` | NO | <NULL> |  | MUL |
| `division` | `varchar(60)` | NO | <NULL> |  |  |
| `title` | `varchar(255)` | NO | <NULL> |  | MUL |
| `original_filename` | `varchar(255)` | NO | <NULL> |  |  |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `file_ext` | `varchar(10)` | YES | <NULL> |  |  |
| `mime_type` | `varchar(100)` | YES | <NULL> |  |  |
| `file_size_bytes` | `int` | NO | `0` |  |  |
| `source_file_sha256` | `char(64)` | YES | <NULL> |  |  |
| `tags` | `varchar(255)` | YES | <NULL> |  |  |
| `extracted_text` | `longtext` | YES | <NULL> |  |  |
| `extraction_status` | `enum('pending','done','unsupported','failed','manual')` | NO | `pending` |  |  |
| `uploaded_by` | `int` | YES | <NULL> |  |  |
| `uploaded_by_name_snapshot` | `varchar(150)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `ftx_document_files_search` (non-unique, FULLTEXT): `title`, `tags`, `extracted_text`
- `idx_document_files_folder` (non-unique, BTREE): `folder_id`
- `idx_document_files_unit_division` (non-unique, BTREE): `unit_code`, `division`
- `PRIMARY` (unique, BTREE): `id`

## `document_folders`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `division` | `varchar(60)` | NO | <NULL> |  |  |
| `parent_id` | `int` | YES | <NULL> |  | MUL |
| `name` | `varchar(150)` | NO | <NULL> |  |  |
| `description` | `varchar(255)` | YES | <NULL> |  |  |
| `sort_order` | `int` | NO | `0` |  |  |
| `created_by` | `int` | YES | <NULL> |  |  |
| `created_by_name_snapshot` | `varchar(150)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_document_folders_parent` (non-unique, BTREE): `parent_id`
- `idx_document_folders_unit_division` (non-unique, BTREE): `unit_code`, `division`
- `PRIMARY` (unique, BTREE): `id`

## `ems_deploy_migrations`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `migration_id` | `varchar(255)` | NO | <NULL> |  | PRI |
| `sha256` | `char(64)` | NO | <NULL> |  |  |
| `status` | `varchar(16)` | NO | `applied` |  |  |
| `applied_at` | `timestamp` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `PRIMARY` (unique, BTREE): `migration_id`

## `ems_sales`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `service_type` | `varchar(50)` | NO | <NULL> |  | MUL |
| `service_detail` | `varchar(100)` | NO | <NULL> |  |  |
| `operasi_tingkat` | `varchar(10)` | YES | <NULL> |  |  |
| `medicine_usage` | `text` | YES | <NULL> |  |  |
| `patient_name` | `varchar(100)` | YES | <NULL> |  |  |
| `location` | `varchar(10)` | YES | <NULL> |  |  |
| `qty` | `int` | YES | `1` |  |  |
| `price` | `int` | NO | `0` |  |  |
| `total` | `int` | NO | `0` |  |  |
| `payment_type` | `varchar(20)` | YES | <NULL> |  | MUL |
| `medic_name` | `varchar(100)` | NO | <NULL> |  |  |
| `medic_jabatan` | `varchar(100)` | NO | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED | MUL |
| `billing_amount` | `int` | YES | `0` |  |  |
| `cash_amount` | `int` | YES | `0` |  |  |
| `doctor_share` | `int` | YES | `0` |  |  |
| `team_share` | `int` | YES | `0` |  |  |
| `unit_code` | `varchar(20)` | YES | <NULL> |  | MUL |

Indexes:
- `idx_date` (non-unique, BTREE): `created_at`
- `idx_ems_sales_unit_code_created_at` (non-unique, BTREE): `unit_code`, `created_at`
- `idx_payment` (non-unique, BTREE): `payment_type`
- `idx_service` (non-unique, BTREE): `service_type`
- `PRIMARY` (unique, BTREE): `id`

## `emt_doj`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int unsigned` | NO | <NULL> | auto_increment | PRI |
| `full_name` | `varchar(150)` | NO | <NULL> |  | MUL |
| `cid` | `varchar(20)` | NO | <NULL> |  | UNI |
| `target_patients` | `int unsigned` | NO | <NULL> |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  | MUL |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_emt_doj_active` (non-unique, BTREE): `is_active`
- `idx_emt_doj_created_by` (non-unique, BTREE): `created_by`
- `idx_emt_doj_full_name` (non-unique, BTREE): `full_name`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_emt_doj_cid` (unique, BTREE): `cid`

Foreign keys:
- `fk_emt_doj_created_by`: `created_by` → `user_rh`.`id`

## `emt_doj_deliveries`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int unsigned` | NO | <NULL> | auto_increment | PRI |
| `emt_id` | `int unsigned` | NO | <NULL> |  | MUL |
| `unit_code` | `enum('roxwood','alta')` | NO | <NULL> |  | MUL |
| `input_by_user_id` | `int` | NO | <NULL> |  | MUL |
| `input_by_name_snapshot` | `varchar(150)` | NO | <NULL> |  |  |
| `delivered_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED | MUL |

Indexes:
- `idx_emt_doj_deliveries_delivered_at` (non-unique, BTREE): `delivered_at`
- `idx_emt_doj_deliveries_emt_id` (non-unique, BTREE): `emt_id`
- `idx_emt_doj_deliveries_input_by` (non-unique, BTREE): `input_by_user_id`
- `idx_emt_doj_deliveries_unit_code` (non-unique, BTREE): `unit_code`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_emt_doj_deliveries_emt`: `emt_id` → `emt_doj`.`id`
- `fk_emt_doj_deliveries_input_by`: `input_by_user_id` → `user_rh`.`id`

## `event_group_members`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `event_group_id` | `int` | NO | <NULL> |  | MUL |
| `user_id` | `int` | NO | <NULL> |  | MUL |

Indexes:
- `event_group_id` (non-unique, BTREE): `event_group_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_group_user` (unique, BTREE): `event_group_id`, `user_id`
- `user_id` (non-unique, BTREE): `user_id`

## `event_groups`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `event_id` | `int` | NO | <NULL> |  | MUL |
| `group_name` | `varchar(50)` | NO | <NULL> |  |  |
| `locked` | `tinyint(1)` | YES | `1` |  |  |
| `created_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `event_id` (non-unique, BTREE): `event_id`
- `PRIMARY` (unique, BTREE): `id`

## `event_participants`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `event_id` | `int` | NO | <NULL> |  | MUL |
| `user_id` | `int` | NO | <NULL> |  |  |
| `registered_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `uniq_event_user` (unique, BTREE): `event_id`, `user_id`

## `event_registration_history`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `event_id` | `int` | NO | <NULL> |  | MUL |
| `user_id` | `int` | NO | <NULL> |  |  |
| `action` | `enum('registered','cancelled')` | NO | <NULL> |  |  |
| `reason` | `varchar(1000)` | YES | <NULL> |  |  |
| `created_at` | `timestamp` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_event_registration_history_event_action` (non-unique, BTREE): `event_id`, `action`, `id`
- `idx_event_registration_history_event_user` (non-unique, BTREE): `event_id`, `user_id`, `id`
- `PRIMARY` (unique, BTREE): `id`

## `events`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `nama_event` | `varchar(150)` | NO | <NULL> |  |  |
| `tanggal_event` | `date` | NO | <NULL> |  |  |
| `lokasi` | `varchar(150)` | YES | <NULL> |  |  |
| `keterangan` | `text` | YES | <NULL> |  |  |
| `is_active` | `tinyint(1)` | YES | `1` |  |  |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`

## `farmasi_activities`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `activity_type` | `varchar(50)` | NO | <NULL> |  |  |
| `medic_user_id` | `int unsigned` | YES | <NULL> |  |  |
| `medic_name` | `varchar(255)` | NO | <NULL> |  |  |
| `description` | `text` | NO | <NULL> |  |  |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED | MUL |

Indexes:
- `idx_created` (non-unique, BTREE): `created_at`
- `PRIMARY` (unique, BTREE): `id`

## `farmasi_audit_reviews`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `review_date` | `date` | NO | <NULL> |  |  |
| `medic_user_id` | `int` | NO | <NULL> |  | MUL |
| `anomaly_score_snapshot` | `int` | NO | `0` |  |  |
| `suspicious_tx_count` | `int` | NO | `0` |  |  |
| `same_second_batch_count` | `int` | NO | `0` |  |  |
| `estimated_loss_amount` | `int` | NO | `0` |  |  |
| `status` | `enum('pending','clarified','manual_entry_after_service','system_gap','confirmed_violation','cleared')` | NO | `pending` |  | MUL |
| `question_prompt` | `text` | YES | <NULL> |  |  |
| `medic_statement` | `text` | YES | <NULL> |  |  |
| `reviewer_notes` | `text` | YES | <NULL> |  |  |
| `reviewed_by` | `int` | YES | <NULL> |  | MUL |
| `reviewed_at` | `datetime` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_farmasi_audit_reviews_medic` (non-unique, BTREE): `medic_user_id`
- `idx_farmasi_audit_reviews_reviewed_by` (non-unique, BTREE): `reviewed_by`
- `idx_farmasi_audit_reviews_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_farmasi_audit_review` (unique, BTREE): `unit_code`, `review_date`, `medic_user_id`

Foreign keys:
- `fk_farmasi_audit_reviews_medic`: `medic_user_id` → `user_rh`.`id`
- `fk_farmasi_audit_reviews_reviewed_by`: `reviewed_by` → `user_rh`.`id`

## `farmasi_hospital_billing_entries`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `billing_date` | `date` | NO | <NULL> |  |  |
| `service_category` | `varchar(50)` | NO | `other` |  | MUL |
| `service_label` | `varchar(150)` | NO | <NULL> |  |  |
| `hospital_billing_amount` | `int` | NO | `0` |  |  |
| `expected_pharmacy_amount` | `int` | YES | <NULL> |  |  |
| `source_reference` | `varchar(150)` | YES | <NULL> |  |  |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | YES | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_farmasi_hospital_billing_category` (non-unique, BTREE): `service_category`
- `idx_farmasi_hospital_billing_created_by` (non-unique, BTREE): `created_by`
- `idx_farmasi_hospital_billing_unit_date` (non-unique, BTREE): `unit_code`, `billing_date`
- `idx_farmasi_hospital_billing_updated_by` (non-unique, BTREE): `updated_by`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_farmasi_hospital_billing_created_by`: `created_by` → `user_rh`.`id`
- `fk_farmasi_hospital_billing_updated_by`: `updated_by` → `user_rh`.`id`

## `farmasi_online_settings`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `max_online_medics` | `int` | YES | `0` |  |  |
| `max_duty_minutes` | `int` | YES | `0` |  |  |
| `cooldown_minutes` | `int` | YES | `0` |  |  |
| `updated_by` | `int` | YES | <NULL> |  |  |
| `updated_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`

## `farmasi_quiz_questions`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int unsigned` | NO | <NULL> | auto_increment | PRI |
| `question_code` | `varchar(32)` | NO | <NULL> |  | UNI |
| `category` | `varchar(100)` | NO | <NULL> |  |  |
| `prompt` | `text` | NO | <NULL> |  |  |
| `option_a` | `text` | NO | <NULL> |  |  |
| `option_b` | `text` | NO | <NULL> |  |  |
| `option_c` | `text` | NO | <NULL> |  |  |
| `option_d` | `text` | NO | <NULL> |  |  |
| `option_e` | `text` | NO | <NULL> |  |  |
| `correct_option` | `char(1)` | NO | <NULL> |  |  |
| `explanation` | `text` | NO | <NULL> |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_farmasi_quiz_questions_active_category` (non-unique, BTREE): `is_active`, `category`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_farmasi_quiz_question_code` (unique, BTREE): `question_code`

## `farmasi_quiz_session_questions`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `session_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `question_id` | `int unsigned` | NO | <NULL> |  | MUL |
| `question_order` | `int` | NO | <NULL> |  |  |
| `prompt` | `text` | NO | <NULL> |  |  |
| `category` | `varchar(100)` | NO | <NULL> |  |  |
| `option_a` | `text` | NO | <NULL> |  |  |
| `option_b` | `text` | NO | <NULL> |  |  |
| `option_c` | `text` | NO | <NULL> |  |  |
| `option_d` | `text` | NO | <NULL> |  |  |
| `option_e` | `text` | NO | <NULL> |  |  |
| `correct_option` | `char(1)` | NO | <NULL> |  |  |
| `explanation` | `text` | NO | <NULL> |  |  |
| `selected_option` | `char(1)` | YES | <NULL> |  |  |
| `is_correct` | `tinyint(1)` | YES | <NULL> |  |  |
| `answered_at` | `datetime` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_farmasi_quiz_session_questions_question` (non-unique, BTREE): `question_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_farmasi_quiz_session_question` (unique, BTREE): `session_id`, `question_order`

Foreign keys:
- `fk_farmasi_quiz_sq_question`: `question_id` → `farmasi_quiz_questions`.`id`
- `fk_farmasi_quiz_sq_session`: `session_id` → `farmasi_quiz_sessions`.`id`

## `farmasi_quiz_sessions`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `session_key` | `varchar(64)` | NO | <NULL> |  | UNI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `display_name` | `varchar(190)` | NO | <NULL> |  |  |
| `week_start` | `date` | NO | <NULL> |  | MUL |
| `generated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `expires_at` | `datetime` | NO | <NULL> |  |  |
| `completed_at` | `datetime` | YES | <NULL> |  |  |
| `total_questions` | `int` | NO | `10` |  |  |
| `score_correct` | `int` | NO | `0` |  |  |
| `score_wrong` | `int` | NO | `0` |  |  |
| `points` | `int` | NO | `0` |  |  |
| `pass_status` | `enum('pending','passed','failed')` | NO | `pending` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_farmasi_quiz_sessions_active` (non-unique, BTREE): `week_start`, `completed_at`, `expires_at`
- `idx_farmasi_quiz_sessions_user_week` (non-unique, BTREE): `user_id`, `week_start`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_farmasi_quiz_session_key` (unique, BTREE): `session_key`

## `farmasi_quiz_weekly_history`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `season_label` | `varchar(120)` | NO | <NULL> |  |  |
| `week_start` | `date` | NO | <NULL> |  | UNI |
| `week_end` | `date` | NO | <NULL> |  |  |
| `winner_user_id` | `int` | NO | <NULL> |  |  |
| `winner_name` | `varchar(190)` | NO | <NULL> |  |  |
| `points` | `int` | NO | `0` |  |  |
| `correct_answers` | `int` | NO | `0` |  |  |
| `wrong_answers` | `int` | NO | `0` |  |  |
| `completed_sessions` | `int` | NO | `0` |  |  |
| `passed_sessions` | `int` | NO | `0` |  |  |
| `finalized_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_farmasi_quiz_week_history_recent` (non-unique, BTREE): `week_start`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_farmasi_quiz_week_history` (unique, BTREE): `week_start`

## `farmasi_quiz_weekly_scores`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `week_start` | `date` | NO | <NULL> |  | MUL |
| `user_id` | `int` | NO | <NULL> |  |  |
| `display_name` | `varchar(190)` | NO | <NULL> |  |  |
| `points` | `int` | NO | `0` |  |  |
| `correct_answers` | `int` | NO | `0` |  |  |
| `wrong_answers` | `int` | NO | `0` |  |  |
| `completed_sessions` | `int` | NO | `0` |  |  |
| `passed_sessions` | `int` | NO | `0` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_farmasi_quiz_weekly_ranking` (non-unique, BTREE): `week_start`, `points`, `correct_answers`, `wrong_answers`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_farmasi_quiz_weekly_score` (unique, BTREE): `week_start`, `user_id`

## `forensic_archives`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `archive_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `private_patient_id` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `visum_result_id` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `archive_title` | `varchar(180)` | NO | <NULL> |  |  |
| `document_type` | `varchar(100)` | NO | <NULL> |  |  |
| `retention_until` | `date` | YES | <NULL> |  |  |
| `status` | `enum('stored','sealed','released')` | NO | `stored` |  | MUL |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `fk_forensic_archives_created_by` (non-unique, BTREE): `created_by`
- `fk_forensic_archives_updated_by` (non-unique, BTREE): `updated_by`
- `idx_forensic_archives_case` (non-unique, BTREE): `private_patient_id`
- `idx_forensic_archives_status` (non-unique, BTREE): `status`
- `idx_forensic_archives_visum` (non-unique, BTREE): `visum_result_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_forensic_archives_code` (unique, BTREE): `archive_code`

Foreign keys:
- `fk_forensic_archives_case`: `private_patient_id` → `forensic_private_patients`.`id`
- `fk_forensic_archives_created_by`: `created_by` → `user_rh`.`id`
- `fk_forensic_archives_updated_by`: `updated_by` → `user_rh`.`id`
- `fk_forensic_archives_visum`: `visum_result_id` → `forensic_visum_results`.`id`

## `forensic_private_access_grants`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `medic_user_id` | `int` | NO | <NULL> |  | UNI |
| `medic_name_snapshot` | `varchar(150)` | YES | <NULL> |  |  |
| `can_view_all` | `tinyint(1)` | NO | `0` |  |  |
| `can_view_own` | `tinyint(1)` | NO | `0` |  |  |
| `can_create` | `tinyint(1)` | NO | `0` |  |  |
| `can_edit` | `tinyint(1)` | NO | `0` |  |  |
| `can_delete` | `tinyint(1)` | NO | `0` |  |  |
| `can_view_forensic_medics` | `tinyint(1)` | NO | `0` |  |  |
| `can_view_private_patients` | `tinyint(1)` | NO | `0` |  |  |
| `can_view_visum_results` | `tinyint(1)` | NO | `0` |  |  |
| `can_view_archive` | `tinyint(1)` | NO | `0` |  |  |
| `granted_by` | `int` | YES | <NULL> |  |  |
| `granted_by_name_snapshot` | `varchar(150)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |
| `patients_view_all` | `tinyint(1)` | NO | `0` |  |  |
| `patients_view_own` | `tinyint(1)` | NO | `0` |  |  |
| `patients_create` | `tinyint(1)` | NO | `0` |  |  |
| `patients_edit` | `tinyint(1)` | NO | `0` |  |  |
| `patients_delete` | `tinyint(1)` | NO | `0` |  |  |
| `visum_view_all` | `tinyint(1)` | NO | `0` |  |  |
| `visum_view_own` | `tinyint(1)` | NO | `0` |  |  |
| `visum_create` | `tinyint(1)` | NO | `0` |  |  |
| `visum_edit` | `tinyint(1)` | NO | `0` |  |  |
| `visum_delete` | `tinyint(1)` | NO | `0` |  |  |
| `archive_view_all` | `tinyint(1)` | NO | `0` |  |  |
| `archive_view_own` | `tinyint(1)` | NO | `0` |  |  |
| `archive_create` | `tinyint(1)` | NO | `0` |  |  |
| `archive_edit` | `tinyint(1)` | NO | `0` |  |  |
| `archive_delete` | `tinyint(1)` | NO | `0` |  |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `uniq_forensic_private_access_medic` (unique, BTREE): `medic_user_id`

## `forensic_private_patients`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `case_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `patient_name` | `varchar(160)` | NO | <NULL> |  |  |
| `medical_record_no` | `varchar(100)` | YES | <NULL> |  |  |
| `medical_record_id` | `int` | YES | <NULL> |  | MUL |
| `identity_number` | `varchar(100)` | YES | <NULL> |  |  |
| `birth_date` | `date` | YES | <NULL> |  |  |
| `gender` | `enum('male','female','unknown')` | NO | `unknown` |  |  |
| `case_type` | `varchar(120)` | NO | <NULL> |  |  |
| `incident_date` | `date` | NO | <NULL> |  | MUL |
| `incident_location` | `varchar(180)` | NO | <NULL> |  |  |
| `confidentiality_level` | `enum('restricted','confidential','sealed')` | NO | `confidential` |  | MUL |
| `status` | `enum('draft','active','closed','archived')` | NO | `draft` |  | MUL |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `fk_forensic_private_patients_created_by` (non-unique, BTREE): `created_by`
- `fk_forensic_private_patients_updated_by` (non-unique, BTREE): `updated_by`
- `idx_forensic_private_patients_confidentiality` (non-unique, BTREE): `confidentiality_level`
- `idx_forensic_private_patients_incident_date` (non-unique, BTREE): `incident_date`
- `idx_forensic_private_patients_medical_record` (non-unique, BTREE): `medical_record_id`
- `idx_forensic_private_patients_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_forensic_private_patients_code` (unique, BTREE): `case_code`

Foreign keys:
- `fk_forensic_private_patients_created_by`: `created_by` → `user_rh`.`id`
- `fk_forensic_private_patients_updated_by`: `updated_by` → `user_rh`.`id`

## `forensic_private_record_logs`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `medical_record_id` | `int` | NO | <NULL> |  | MUL |
| `resource_type` | `varchar(30)` | NO | `rekam_medis_private` |  | MUL |
| `action` | `enum('created','viewed','edited','deleted')` | NO | <NULL> |  |  |
| `actor_user_id` | `int` | YES | <NULL> |  |  |
| `actor_name_snapshot` | `varchar(150)` | YES | <NULL> |  |  |
| `notes` | `varchar(255)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_forensic_private_logs_record` (non-unique, BTREE): `medical_record_id`
- `idx_forensic_private_logs_record_created` (non-unique, BTREE): `medical_record_id`, `created_at`
- `idx_forensic_private_logs_resource` (non-unique, BTREE): `resource_type`, `medical_record_id`
- `PRIMARY` (unique, BTREE): `id`

## `forensic_visum_results`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `visum_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `private_patient_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `examination_date` | `date` | NO | <NULL> |  | MUL |
| `doctor_user_id` | `int` | NO | <NULL> |  | MUL |
| `requesting_party` | `varchar(180)` | NO | <NULL> |  |  |
| `finding_summary` | `text` | NO | <NULL> |  |  |
| `conclusion_text` | `text` | YES | <NULL> |  |  |
| `recommendation_text` | `text` | YES | <NULL> |  |  |
| `status` | `enum('draft','issued','revised','archived')` | NO | `draft` |  | MUL |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `fk_forensic_visum_results_created_by` (non-unique, BTREE): `created_by`
- `fk_forensic_visum_results_doctor` (non-unique, BTREE): `doctor_user_id`
- `fk_forensic_visum_results_updated_by` (non-unique, BTREE): `updated_by`
- `idx_forensic_visum_results_case` (non-unique, BTREE): `private_patient_id`
- `idx_forensic_visum_results_exam_date` (non-unique, BTREE): `examination_date`
- `idx_forensic_visum_results_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_forensic_visum_results_code` (unique, BTREE): `visum_code`

Foreign keys:
- `fk_forensic_visum_results_case`: `private_patient_id` → `forensic_private_patients`.`id`
- `fk_forensic_visum_results_created_by`: `created_by` → `user_rh`.`id`
- `fk_forensic_visum_results_doctor`: `doctor_user_id` → `user_rh`.`id`
- `fk_forensic_visum_results_updated_by`: `updated_by` → `user_rh`.`id`

## `general_affair_cooperation_members`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int unsigned` | NO | <NULL> | auto_increment | PRI |
| `cooperation_id` | `int unsigned` | NO | <NULL> |  | MUL |
| `citizen_id` | `varchar(30)` | NO | <NULL> |  | MUL |
| `member_name` | `varchar(150)` | YES | <NULL> |  |  |
| `identity_id` | `int` | YES | <NULL> |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_ga_coop_member_lookup` (non-unique, BTREE): `citizen_id`, `is_active`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_ga_coop_member` (unique, BTREE): `cooperation_id`, `citizen_id`

Foreign keys:
- `fk_ga_coop_member_cooperation`: `cooperation_id` → `general_affair_cooperations`.`id`

## `general_affair_cooperation_packages`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int unsigned` | NO | <NULL> | auto_increment | PRI |
| `cooperation_id` | `int unsigned` | NO | <NULL> |  | MUL |
| `package_id` | `int` | NO | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_ga_coop_package_lookup` (non-unique, BTREE): `package_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_ga_coop_package` (unique, BTREE): `cooperation_id`, `package_id`

Foreign keys:
- `fk_ga_coop_package_cooperation`: `cooperation_id` → `general_affair_cooperations`.`id`

## `general_affair_cooperations`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int unsigned` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `institution_name` | `varchar(150)` | NO | <NULL> |  |  |
| `period_type` | `enum('daily','weekly','monthly')` | NO | `daily` |  |  |
| `notes` | `text` | YES | <NULL> |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  |  |
| `created_by` | `int` | YES | <NULL> |  |  |
| `updated_by` | `int` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_ga_coop_unit_active` (non-unique, BTREE): `unit_code`, `is_active`
- `PRIMARY` (unique, BTREE): `id`

## `general_affair_visits`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `visit_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `visitor_name` | `varchar(150)` | NO | <NULL> |  |  |
| `institution_name` | `varchar(150)` | YES | <NULL> |  |  |
| `visitor_phone` | `varchar(50)` | YES | <NULL> |  |  |
| `visit_purpose` | `text` | NO | <NULL> |  |  |
| `visit_date` | `date` | NO | <NULL> |  | MUL |
| `start_time` | `time` | NO | <NULL> |  |  |
| `end_time` | `time` | YES | <NULL> |  |  |
| `location` | `varchar(150)` | NO | <NULL> |  |  |
| `pic_user_id` | `int` | NO | <NULL> |  | MUL |
| `status` | `enum('scheduled','confirmed','in_progress','completed','cancelled')` | NO | `scheduled` |  | MUL |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_general_affair_visits_created_by` (non-unique, BTREE): `created_by`
- `idx_general_affair_visits_date` (non-unique, BTREE): `visit_date`
- `idx_general_affair_visits_pic_user` (non-unique, BTREE): `pic_user_id`
- `idx_general_affair_visits_status` (non-unique, BTREE): `status`
- `idx_general_affair_visits_updated_by` (non-unique, BTREE): `updated_by`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_general_affair_visits_code` (unique, BTREE): `visit_code`

Foreign keys:
- `fk_general_affair_visits_created_by`: `created_by` → `user_rh`.`id`
- `fk_general_affair_visits_pic_user`: `pic_user_id` → `user_rh`.`id`
- `fk_general_affair_visits_updated_by`: `updated_by` → `user_rh`.`id`

## `identity_master`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `citizen_id` | `varchar(32)` | NO | <NULL> |  | UNI |
| `first_name` | `varchar(100)` | NO | <NULL> |  | MUL |
| `last_name` | `varchar(100)` | NO | <NULL> |  |  |
| `dob` | `date` | YES | <NULL> |  |  |
| `sex` | `enum('M','F')` | YES | <NULL> |  |  |
| `nationality` | `varchar(50)` | YES | <NULL> |  |  |
| `image_path` | `varchar(255)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | YES | <NULL> | on update CURRENT_TIMESTAMP |  |
| `active_version_id` | `bigint unsigned` | YES | <NULL> |  | MUL |

Indexes:
- `fk_identity_active_version` (non-unique, BTREE): `active_version_id`
- `idx_identity_name` (non-unique, BTREE): `first_name`, `last_name`
- `PRIMARY` (unique, BTREE): `id`
- `uq_identity_citizen` (unique, BTREE): `citizen_id`

Foreign keys:
- `fk_identity_active_version`: `active_version_id` → `identity_versions`.`id`

## `identity_versions`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `identity_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `citizen_id` | `varchar(32)` | NO | <NULL> |  |  |
| `first_name` | `varchar(100)` | NO | <NULL> |  |  |
| `last_name` | `varchar(100)` | NO | <NULL> |  |  |
| `dob` | `date` | YES | <NULL> |  |  |
| `sex` | `enum('M','F')` | YES | <NULL> |  |  |
| `nationality` | `varchar(50)` | YES | <NULL> |  |  |
| `image_path` | `varchar(255)` | YES | <NULL> |  |  |
| `change_reason` | `text` | YES | <NULL> |  |  |
| `changed_by` | `bigint unsigned` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_versions_identity` (non-unique, BTREE): `identity_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_versions_identity`: `identity_id` → `identity_master`.`id`

## `incoming_letter_attachments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `incoming_letter_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `file_name` | `varchar(255)` | YES | <NULL> |  |  |
| `extracted_text` | `mediumtext` | YES | <NULL> |  | MUL |
| `extraction_status` | `enum('pending','done','unsupported','failed','manual')` | NO | `pending` |  |  |
| `sort_order` | `int` | NO | `1` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `ftx_incoming_letter_attachments_text` (non-unique, FULLTEXT): `extracted_text`
- `idx_incoming_letter_attachments_letter` (non-unique, BTREE): `incoming_letter_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_incoming_letter_attachments_letter`: `incoming_letter_id` → `incoming_letters`.`id`

## `incoming_letters`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `letter_code` | `varchar(32)` | NO | <NULL> |  | UNI |
| `institution_name` | `varchar(160)` | NO | <NULL> |  |  |
| `sender_name` | `varchar(160)` | NO | <NULL> |  |  |
| `sender_phone` | `varchar(64)` | NO | <NULL> |  |  |
| `meeting_topic` | `varchar(255)` | NO | <NULL> |  |  |
| `appointment_date` | `date` | NO | <NULL> |  |  |
| `appointment_time` | `time` | NO | <NULL> |  |  |
| `division_scope` | `varchar(64)` | NO | `All Divisi` |  | MUL |
| `target_user_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `target_name_snapshot` | `varchar(160)` | NO | <NULL> |  |  |
| `target_role_snapshot` | `varchar(64)` | NO | <NULL> |  |  |
| `notes` | `text` | YES | <NULL> |  |  |
| `status` | `varchar(16)` | NO | `unread` |  | MUL |
| `submitted_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `read_by` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `read_at` | `datetime` | YES | <NULL> |  |  |
| `created_ip` | `varchar(64)` | YES | <NULL> |  |  |

Indexes:
- `idx_incoming_division_scope` (non-unique, BTREE): `division_scope`
- `idx_incoming_read_by` (non-unique, BTREE): `read_by`
- `idx_incoming_status_submitted` (non-unique, BTREE): `status`, `submitted_at`
- `idx_incoming_target_status` (non-unique, BTREE): `target_user_id`, `status`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_incoming_letter_code` (unique, BTREE): `letter_code`

## `interview_criteria`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `code` | `varchar(50)` | NO | <NULL> |  | UNI |
| `label` | `varchar(100)` | NO | <NULL> |  |  |
| `description` | `text` | YES | <NULL> |  |  |
| `weight` | `int` | YES | `1` |  |  |
| `is_active` | `tinyint(1)` | YES | `1` |  |  |
| `recruitment_type` | `enum('all','medical_candidate','assistant_manager')` | NO | `all` |  |  |

Indexes:
- `code` (unique, BTREE): `code`
- `PRIMARY` (unique, BTREE): `id`

## `medic_operasi_plastik`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `id_user` | `int` | NO | <NULL> |  | MUL |
| `tanggal` | `date` | NO | <NULL> |  | MUL |
| `jenis_operasi` | `enum('Rekonstruksi Wajah','Suntik Putih')` | NO | <NULL> |  |  |
| `alasan` | `text` | NO | <NULL> |  |  |
| `status` | `enum('pending','approved','rejected')` | NO | `pending` |  |  |
| `approved_by` | `int` | YES | <NULL> |  | MUL |
| `approved_at` | `datetime` | YES | <NULL> |  |  |
| `id_penanggung_jawab` | `int` | NO | <NULL> |  | MUL |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `fk_oplas_approved_by` (non-unique, BTREE): `approved_by`
- `fk_oplas_penanggung` (non-unique, BTREE): `id_penanggung_jawab`
- `idx_tanggal` (non-unique, BTREE): `tanggal`
- `idx_user` (non-unique, BTREE): `id_user`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_oplas_approved_by`: `approved_by` → `user_rh`.`id`
- `fk_oplas_penanggung`: `id_penanggung_jawab` → `user_rh`.`id`
- `fk_oplas_user`: `id_user` → `user_rh`.`id`

## `medical_applicants`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `ic_name` | `varchar(150)` | NO | <NULL> |  |  |
| `citizen_id` | `varchar(50)` | YES | <NULL> |  | MUL |
| `jenis_kelamin` | `enum('Laki-laki','Perempuan')` | YES | <NULL> |  |  |
| `ooc_age` | `int` | NO | <NULL> |  |  |
| `ic_phone` | `varchar(30)` | NO | <NULL> |  |  |
| `medical_experience` | `text` | YES | <NULL> |  |  |
| `city_duration` | `varchar(100)` | YES | <NULL> |  |  |
| `online_schedule` | `varchar(150)` | YES | <NULL> |  |  |
| `other_city_responsibility` | `text` | YES | <NULL> |  |  |
| `motivation` | `text` | YES | <NULL> |  |  |
| `work_principle` | `text` | YES | <NULL> |  |  |
| `academy_ready` | `enum('ya','tidak')` | NO | <NULL> |  |  |
| `academy_reason` | `text` | YES | <NULL> |  |  |
| `rule_commitment` | `enum('ya','tidak')` | NO | <NULL> |  |  |
| `duty_duration` | `varchar(150)` | YES | <NULL> |  |  |
| `recruitment_type` | `enum('medical_candidate','assistant_manager')` | NO | `medical_candidate` |  | MUL |
| `target_role` | `varchar(100)` | YES | <NULL> |  |  |
| `target_division` | `varchar(150)` | YES | <NULL> |  |  |
| `ga_batch` | `int` | YES | <NULL> |  |  |
| `status` | `enum('submitted','ai_test','ai_completed','interview','final_review','accepted','rejected')` | YES | `submitted` |  |  |
| `rejection_stage` | `enum('ai','interview')` | YES | <NULL> |  |  |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_medical_applicants_citizen_id` (non-unique, BTREE): `citizen_id`
- `idx_medical_applicants_recruitment_type` (non-unique, BTREE): `recruitment_type`
- `PRIMARY` (unique, BTREE): `id`

## `medical_record_api_sync_runs`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `provider` | `varchar(50)` | NO | `medical_center` |  | MUL |
| `hospital_code` | `varchar(50)` | NO | <NULL> |  |  |
| `status` | `enum('synced','failed','needs_review')` | NO | <NULL> |  |  |
| `pages_fetched` | `int unsigned` | NO | `0` |  |  |
| `records_received` | `int unsigned` | NO | `0` |  |  |
| `records_stored` | `int unsigned` | NO | `0` |  |  |
| `records_skipped` | `int unsigned` | NO | `0` |  |  |
| `error_message` | `text` | YES | <NULL> |  |  |
| `started_at` | `datetime` | NO | <NULL> |  |  |
| `finished_at` | `datetime` | NO | <NULL> |  |  |

Indexes:
- `idx_mrasr_lookup` (non-unique, BTREE): `provider`, `hospital_code`, `finished_at`
- `PRIMARY` (unique, BTREE): `id`

## `medical_record_assistants`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `medical_record_id` | `int` | NO | <NULL> |  | MUL |
| `assistant_user_id` | `int` | NO | <NULL> |  | MUL |
| `sort_order` | `int` | NO | `1` |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_mra_assistant_user_id` (non-unique, BTREE): `assistant_user_id`
- `idx_mra_record_id` (non-unique, BTREE): `medical_record_id`
- `idx_mra_sort_order` (non-unique, BTREE): `sort_order`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_mra_assistant`: `assistant_user_id` → `user_rh`.`id`
- `fk_mra_record`: `medical_record_id` → `medical_records`.`id`

## `medical_record_integrations`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `provider` | `varchar(50)` | NO | `medical_center` |  | MUL |
| `hospital_code` | `varchar(50)` | NO | <NULL> |  |  |
| `remote_record_id` | `varchar(100)` | NO | <NULL> |  |  |
| `remote_event_at` | `datetime` | YES | <NULL> |  | MUL |
| `remote_created_at` | `datetime` | YES | <NULL> |  |  |
| `remote_updated_at` | `datetime` | YES | <NULL> |  |  |
| `patient_name` | `varchar(255)` | YES | <NULL> |  |  |
| `record_payload_json` | `longtext` | NO | <NULL> |  |  |
| `payload_hash` | `char(64)` | NO | <NULL> |  |  |
| `sync_state` | `enum('synced','needs_review','stale')` | NO | `synced` |  | MUL |
| `last_pulled_at` | `datetime` | NO | <NULL> |  | MUL |
| `last_error` | `text` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_mri_last_pulled_at` (non-unique, BTREE): `last_pulled_at`
- `idx_mri_remote_event_at` (non-unique, BTREE): `remote_event_at`
- `idx_mri_sync_state` (non-unique, BTREE): `sync_state`
- `PRIMARY` (unique, BTREE): `id`
- `uq_mri_provider_hospital_remote` (unique, BTREE): `provider`, `hospital_code`, `remote_record_id`

## `medical_record_supporting_images`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `medical_record_id` | `int` | NO | <NULL> |  | MUL |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `sort_order` | `int` | NO | `1` |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_mrsi_record_id` (non-unique, BTREE): `medical_record_id`
- `idx_mrsi_sort_order` (non-unique, BTREE): `sort_order`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_mrsi_record`: `medical_record_id` → `medical_records`.`id`

## `medical_record_validation_findings`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `medical_record_id` | `int` | NO | <NULL> |  | MUL |
| `subject_user_id` | `int` | YES | <NULL> |  | MUL |
| `rule_key` | `varchar(100)` | NO | <NULL> |  |  |
| `source` | `enum('offline','ai')` | NO | `offline` |  |  |
| `severity` | `enum('administrative','review','risk')` | NO | `administrative` |  |  |
| `finding` | `text` | NO | <NULL> |  |  |
| `recommendation` | `text` | YES | <NULL> |  |  |
| `reference_title` | `varchar(255)` | YES | <NULL> |  |  |
| `reference_location` | `varchar(100)` | YES | <NULL> |  |  |
| `reference_url` | `varchar(500)` | YES | <NULL> |  |  |
| `status` | `enum('pending','ignored','notice_sent','reported','resolved')` | NO | `pending` |  | MUL |
| `disciplinary_case_id` | `bigint unsigned` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_medical_validation_status` (non-unique, BTREE): `status`, `source`
- `idx_medical_validation_subject` (non-unique, BTREE): `subject_user_id`
- `PRIMARY` (unique, BTREE): `id`
- `uq_medical_validation_record_rule` (unique, BTREE): `medical_record_id`, `rule_key`

## `medical_records`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `source_provider` | `varchar(50)` | YES | <NULL> |  | MUL |
| `source_hospital` | `varchar(50)` | YES | <NULL> |  |  |
| `remote_record_id` | `varchar(100)` | YES | <NULL> |  |  |
| `remote_record_url` | `varchar(255)` | YES | <NULL> |  |  |
| `remote_event_at` | `datetime` | YES | <NULL> |  | MUL |
| `remote_created_at` | `datetime` | YES | <NULL> |  |  |
| `remote_updated_at` | `datetime` | YES | <NULL> |  |  |
| `remote_sync_state` | `enum('synced','stale','needs_review')` | YES | <NULL> |  | MUL |
| `remote_last_pulled_at` | `datetime` | YES | <NULL> |  |  |
| `remote_last_error` | `text` | YES | <NULL> |  |  |
| `remote_payload_json` | `longtext` | YES | <NULL> |  |  |
| `remote_medical_details_json` | `longtext` | YES | <NULL> |  |  |
| `remote_team_json` | `longtext` | YES | <NULL> |  |  |
| `remote_dpjp_json` | `longtext` | YES | <NULL> |  |  |
| `remote_assistants_json` | `longtext` | YES | <NULL> |  |  |
| `remote_photos_json` | `longtext` | YES | <NULL> |  |  |
| `record_code` | `varchar(100)` | YES | <NULL> |  | UNI |
| `patient_name` | `varchar(100)` | NO | <NULL> |  | MUL |
| `patient_citizen_id` | `varchar(50)` | YES | <NULL> |  | MUL |
| `patient_occupation` | `varchar(50)` | YES | `Civilian` |  |  |
| `patient_dob` | `date` | YES | <NULL> |  | MUL |
| `patient_phone` | `varchar(20)` | YES | <NULL> |  |  |
| `patient_gender` | `enum('Laki-laki','Perempuan')` | YES | <NULL> |  |  |
| `patient_blood_type` | `varchar(20)` | YES | <NULL> |  |  |
| `remote_record_number` | `varchar(100)` | YES | <NULL> |  |  |
| `patient_address` | `varchar(255)` | YES | `INDONESIA` |  |  |
| `patient_status` | `varchar(50)` | YES | <NULL> |  |  |
| `remote_location` | `varchar(255)` | YES | <NULL> |  |  |
| `remote_diagnosis` | `text` | YES | <NULL> |  |  |
| `remote_anamnesis` | `longtext` | YES | <NULL> |  |  |
| `remote_past_medical_history` | `text` | YES | <NULL> |  |  |
| `remote_family_history` | `text` | YES | <NULL> |  |  |
| `remote_allergy_history` | `text` | YES | <NULL> |  |  |
| `remote_medication_history` | `text` | YES | <NULL> |  |  |
| `remote_general_condition` | `varchar(255)` | YES | <NULL> |  |  |
| `remote_gcs` | `varchar(100)` | YES | <NULL> |  |  |
| `remote_blood_pressure` | `varchar(100)` | YES | <NULL> |  |  |
| `remote_pulse` | `varchar(100)` | YES | <NULL> |  |  |
| `remote_respiratory_rate` | `varchar(100)` | YES | <NULL> |  |  |
| `remote_temperature` | `varchar(100)` | YES | <NULL> |  |  |
| `remote_oxygen_saturation` | `varchar(100)` | YES | <NULL> |  |  |
| `remote_operation_name` | `varchar(500)` | YES | <NULL> |  |  |
| `remote_operation_start_at` | `varchar(100)` | YES | <NULL> |  |  |
| `remote_operation_end_at` | `varchar(100)` | YES | <NULL> |  |  |
| `remote_operation_steps` | `longtext` | YES | <NULL> |  |  |
| `remote_operation_result` | `longtext` | YES | <NULL> |  |  |
| `remote_anesthesia_type` | `varchar(255)` | YES | <NULL> |  |  |
| `remote_anesthesia_officer` | `varchar(255)` | YES | <NULL> |  |  |
| `remote_preop_medications` | `longtext` | YES | <NULL> |  |  |
| `remote_postop_medications` | `longtext` | YES | <NULL> |  |  |
| `remote_laboratory_result` | `longtext` | YES | <NULL> |  |  |
| `remote_radiology_result` | `longtext` | YES | <NULL> |  |  |
| `remote_postop_advice` | `longtext` | YES | <NULL> |  |  |
| `remote_aldrete` | `longtext` | YES | <NULL> |  |  |
| `ktp_file_path` | `varchar(255)` | YES | <NULL> |  |  |
| `mri_file_path` | `varchar(255)` | YES | <NULL> |  |  |
| `visum_letter_file_path` | `varchar(255)` | YES | <NULL> |  |  |
| `medical_result_html` | `text` | NO | <NULL> |  |  |
| `doctor_id` | `int` | YES | <NULL> |  | MUL |
| `assistant_id` | `int` | YES | <NULL> |  | MUL |
| `operasi_type` | `enum('major','minor')` | NO | <NULL> |  |  |
| `jenis_operasi` | `varchar(255)` | YES | <NULL> |  |  |
| `visibility_scope` | `enum('standard','forensic_private')` | NO | `standard` |  | MUL |
| `created_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED | MUL |
| `updated_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_assistant_id` (non-unique, BTREE): `assistant_id`
- `idx_created_at` (non-unique, BTREE): `created_at`
- `idx_created_by` (non-unique, BTREE): `created_by`
- `idx_doctor_id` (non-unique, BTREE): `doctor_id`
- `idx_medical_records_patient_citizen_id` (non-unique, BTREE): `patient_citizen_id`
- `idx_medical_records_remote_event` (non-unique, BTREE): `remote_event_at`
- `idx_medical_records_remote_sync` (non-unique, BTREE): `remote_sync_state`
- `idx_medical_records_visibility_scope` (non-unique, BTREE): `visibility_scope`
- `idx_patient_dob` (non-unique, BTREE): `patient_dob`
- `idx_patient_name` (non-unique, BTREE): `patient_name`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_medical_records_record_code` (unique, BTREE): `record_code`
- `uq_medical_records_remote_identity` (unique, BTREE): `source_provider`, `source_hospital`, `remote_record_id`

Foreign keys:
- `fk_mr_assistant`: `assistant_id` → `user_rh`.`id`
- `fk_mr_created_by`: `created_by` → `user_rh`.`id`
- `fk_mr_doctor`: `doctor_id` → `user_rh`.`id`

## `medical_regulations`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `category` | `varchar(50)` | NO | <NULL> |  |  |
| `code` | `varchar(50)` | NO | <NULL> |  | UNI |
| `name` | `varchar(100)` | NO | <NULL> |  |  |
| `location` | `varchar(50)` | YES | <NULL> |  |  |
| `price_type` | `enum('FIXED','RANGE')` | NO | <NULL> |  |  |
| `price_min` | `int` | NO | `0` |  |  |
| `price_max` | `int` | NO | `0` |  |  |
| `cash_amount` | `int` | NO | `0` |  |  |
| `cash_max_amount` | `int` | NO | `0` |  |  |
| `billing_amount` | `int` | NO | `0` |  |  |
| `billing_max_amount` | `int` | NO | `0` |  |  |
| `payment_type` | `enum('CASH','INVOICE','BILLING')` | NO | <NULL> |  |  |
| `duration_minutes` | `int` | YES | <NULL> |  |  |
| `notes` | `text` | YES | <NULL> |  |  |
| `is_active` | `tinyint(1)` | YES | `1` |  |  |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `code` (unique, BTREE): `code`
- `PRIMARY` (unique, BTREE): `id`

## `meeting_minutes`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `incoming_letter_id` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `outgoing_letter_id` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `minutes_code` | `varchar(32)` | NO | <NULL> |  | UNI |
| `meeting_title` | `varchar(255)` | NO | <NULL> |  |  |
| `meeting_date` | `date` | NO | <NULL> |  | MUL |
| `meeting_time` | `time` | NO | <NULL> |  |  |
| `division_scope` | `varchar(64)` | NO | `All Divisi` |  | MUL |
| `revision_count` | `int unsigned` | NO | `0` |  | MUL |
| `revision_label` | `varchar(32)` | YES | <NULL> |  |  |
| `participants` | `text` | NO | <NULL> |  |  |
| `summary` | `text` | NO | <NULL> |  |  |
| `decisions` | `text` | YES | <NULL> |  |  |
| `follow_up` | `text` | YES | <NULL> |  |  |
| `created_by` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `updated_by` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | YES | <NULL> |  |  |

Indexes:
- `idx_minutes_created_by` (non-unique, BTREE): `created_by`
- `idx_minutes_division_scope` (non-unique, BTREE): `division_scope`
- `idx_minutes_incoming_letter` (non-unique, BTREE): `incoming_letter_id`
- `idx_minutes_meeting_date` (non-unique, BTREE): `meeting_date`, `meeting_time`
- `idx_minutes_outgoing_letter` (non-unique, BTREE): `outgoing_letter_id`
- `idx_minutes_revision_count` (non-unique, BTREE): `revision_count`
- `idx_minutes_updated_by` (non-unique, BTREE): `updated_by`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_minutes_code` (unique, BTREE): `minutes_code`

## `meeting_minutes_attachments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `meeting_minutes_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `file_name` | `varchar(255)` | YES | <NULL> |  |  |
| `extracted_text` | `mediumtext` | YES | <NULL> |  | MUL |
| `extraction_status` | `enum('pending','done','unsupported','failed','manual')` | NO | `pending` |  |  |
| `sort_order` | `int` | NO | `1` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `ftx_meeting_minutes_attachments_text` (non-unique, FULLTEXT): `extracted_text`
- `idx_meeting_minutes_attachments_minutes` (non-unique, BTREE): `meeting_minutes_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_meeting_minutes_attachments_minutes`: `meeting_minutes_id` → `meeting_minutes`.`id`

## `ocr_api_key_bootstrap`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `tinyint unsigned` | NO | <NULL> |  | PRI |
| `legacy_imported` | `tinyint(1)` | NO | `0` |  |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`

## `ocr_api_key_rotation`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `tinyint unsigned` | NO | <NULL> |  | PRI |
| `next_key_id` | `bigint unsigned` | YES | <NULL> |  |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`

## `ocr_api_keys`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `label` | `varchar(100)` | NO | <NULL> |  |  |
| `encrypted_key` | `text` | NO | <NULL> |  |  |
| `enabled` | `tinyint(1)` | NO | `1` |  | MUL |
| `last_tested_at` | `datetime` | YES | <NULL> |  |  |
| `last_test_status` | `varchar(24)` | YES | <NULL> |  |  |
| `last_error_category` | `varchar(32)` | YES | <NULL> |  |  |
| `last_error_at` | `datetime` | YES | <NULL> |  |  |
| `last_success_at` | `datetime` | YES | <NULL> |  |  |
| `count_engine1` | `int unsigned` | YES | <NULL> |  |  |
| `count_engine2` | `int unsigned` | YES | <NULL> |  |  |
| `count_engine3` | `int unsigned` | YES | <NULL> |  |  |
| `usage_checked_at` | `datetime` | YES | <NULL> |  |  |
| `last_used_at` | `datetime(6)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_ocr_api_keys_enabled` (non-unique, BTREE): `enabled`, `id`
- `PRIMARY` (unique, BTREE): `id`

## `outgoing_letter_attachments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `outgoing_letter_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `file_name` | `varchar(255)` | YES | <NULL> |  |  |
| `extracted_text` | `mediumtext` | YES | <NULL> |  | MUL |
| `extraction_status` | `enum('pending','done','unsupported','failed','manual')` | NO | `pending` |  |  |
| `sort_order` | `int` | NO | `1` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `ftx_outgoing_letter_attachments_text` (non-unique, FULLTEXT): `extracted_text`
- `idx_outgoing_letter_attachments_letter` (non-unique, BTREE): `outgoing_letter_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_outgoing_letter_attachments_letter`: `outgoing_letter_id` → `outgoing_letters`.`id`

## `outgoing_letters`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `outgoing_code` | `varchar(32)` | NO | <NULL> |  | UNI |
| `incoming_letter_id` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `institution_name` | `varchar(160)` | NO | <NULL> |  |  |
| `recipient_name` | `varchar(160)` | YES | <NULL> |  |  |
| `recipient_contact` | `varchar(64)` | YES | <NULL> |  |  |
| `subject` | `varchar(255)` | NO | <NULL> |  |  |
| `letter_body` | `text` | NO | <NULL> |  |  |
| `appointment_date` | `date` | YES | <NULL> |  |  |
| `appointment_time` | `time` | YES | <NULL> |  |  |
| `division_scope` | `varchar(64)` | NO | `All Divisi` |  | MUL |
| `revision_count` | `int unsigned` | NO | `0` |  | MUL |
| `revision_label` | `varchar(32)` | YES | <NULL> |  |  |
| `created_by` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `updated_by` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED | MUL |
| `updated_at` | `datetime` | YES | <NULL> |  |  |

Indexes:
- `idx_outgoing_created_at` (non-unique, BTREE): `created_at`
- `idx_outgoing_created_by` (non-unique, BTREE): `created_by`
- `idx_outgoing_division_scope` (non-unique, BTREE): `division_scope`
- `idx_outgoing_incoming_letter` (non-unique, BTREE): `incoming_letter_id`
- `idx_outgoing_revision_count` (non-unique, BTREE): `revision_count`
- `idx_outgoing_updated_by` (non-unique, BTREE): `updated_by`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_outgoing_code` (unique, BTREE): `outgoing_code`

## `packages`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `name` | `varchar(100)` | NO | <NULL> |  |  |
| `bandage_qty` | `int` | NO | `0` |  |  |
| `ifaks_qty` | `int` | NO | `0` |  |  |
| `painkiller_qty` | `int` | NO | `0` |  |  |
| `price` | `int` | NO | <NULL> |  |  |
| `unit_code` | `varchar(20)` | YES | <NULL> |  | MUL |

Indexes:
- `idx_packages_unit_code_name` (non-unique, BTREE): `unit_code`, `name`
- `PRIMARY` (unique, BTREE): `id`

## `police_partnership_records`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `police_badge_no` | `varchar(50)` | NO | <NULL> |  | MUL |
| `badge_file_path` | `varchar(255)` | YES | <NULL> |  |  |
| `action_type` | `varchar(100)` | NO | <NULL> |  |  |
| `treatment_detail` | `text` | YES | <NULL> |  |  |
| `service_date` | `date` | NO | <NULL> |  | MUL |
| `service_at` | `datetime` | YES | <NULL> |  | MUL |
| `input_by_user_id` | `int` | YES | <NULL> |  | MUL |
| `input_by_name` | `varchar(150)` | NO | <NULL> |  |  |
| `input_by_position` | `varchar(100)` | YES | <NULL> |  |  |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `amount` | `int` | NO | `1000` |  |  |
| `amount_updated_by` | `varchar(150)` | YES | <NULL> |  |  |
| `amount_updated_at` | `datetime` | YES | <NULL> |  |  |
| `pricing_mode` | `varchar(20)` | NO | `per_qty` |  |  |
| `payment_status` | `varchar(20)` | NO | `pending` |  |  |
| `paid_at` | `datetime` | YES | <NULL> |  |  |
| `paid_by` | `varchar(200)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_ppr_badge` (non-unique, BTREE): `police_badge_no`
- `idx_ppr_input_by_user_id` (non-unique, BTREE): `input_by_user_id`
- `idx_ppr_service_at` (non-unique, BTREE): `service_at`
- `idx_ppr_service_date` (non-unique, BTREE): `service_date`
- `idx_ppr_unit_date` (non-unique, BTREE): `unit_code`, `service_date`
- `PRIMARY` (unique, BTREE): `id`

## `position_promotion_request_operations`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `request_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `sort_order` | `int` | NO | `1` |  |  |
| `patient_name` | `varchar(160)` | NO | <NULL> |  |  |
| `procedure_name` | `varchar(160)` | NO | <NULL> |  |  |
| `dpjp` | `varchar(160)` | NO | <NULL> |  |  |
| `operation_role` | `varchar(32)` | YES | <NULL> |  |  |
| `operation_level` | `varchar(16)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_request` (non-unique, BTREE): `request_id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_promo_ops_req`: `request_id` → `position_promotion_requests`.`id`

## `position_promotion_requests`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `from_position` | `varchar(64)` | NO | <NULL> |  |  |
| `to_position` | `varchar(64)` | NO | <NULL> |  |  |
| `status` | `varchar(16)` | NO | `pending` |  | MUL |
| `requirement_notes_snapshot` | `text` | YES | <NULL> |  |  |
| `min_days_since_join_snapshot` | `int` | YES | <NULL> |  |  |
| `min_operations_snapshot` | `int` | YES | <NULL> |  |  |
| `join_date_snapshot` | `date` | YES | <NULL> |  |  |
| `batch_snapshot` | `int` | YES | <NULL> |  |  |
| `duty_note_snapshot` | `text` | YES | <NULL> |  |  |
| `case_title` | `varchar(255)` | YES | <NULL> |  |  |
| `case_subject` | `text` | YES | <NULL> |  |  |
| `submitted_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `reviewed_at` | `datetime` | YES | <NULL> |  |  |
| `reviewed_by` | `bigint unsigned` | YES | <NULL> |  |  |
| `reviewer_note` | `text` | YES | <NULL> |  |  |

Indexes:
- `idx_status_submitted` (non-unique, BTREE): `status`, `submitted_at`
- `idx_user_status` (non-unique, BTREE): `user_id`, `status`
- `PRIMARY` (unique, BTREE): `id`

## `position_promotion_requirements`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `from_position` | `varchar(64)` | NO | <NULL> |  | MUL |
| `to_position` | `varchar(64)` | NO | <NULL> |  |  |
| `min_days_since_join` | `int` | YES | <NULL> |  |  |
| `min_operations` | `int` | YES | <NULL> |  |  |
| `min_operations_minor` | `int` | YES | <NULL> |  |  |
| `min_operations_major` | `int` | YES | <NULL> |  |  |
| `dpjp_minor` | `tinyint unsigned` | YES | `0` |  |  |
| `dpjp_major` | `tinyint unsigned` | YES | `0` |  |  |
| `required_documents` | `varchar(255)` | YES | <NULL> |  |  |
| `operation_type` | `varchar(32)` | YES | <NULL> |  |  |
| `operation_role` | `varchar(32)` | YES | <NULL> |  |  |
| `notes` | `text` | YES | <NULL> |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  |  |
| `updated_by` | `bigint unsigned` | YES | <NULL> |  |  |
| `updated_at` | `datetime` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `uniq_transition` (unique, BTREE): `from_position`, `to_position`

## `recruitment_portal_settings`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `tinyint unsigned` | NO | <NULL> |  | PRI |
| `track` | `varchar(30)` | NO | `medical_candidate` |  | UNI |
| `is_open` | `tinyint(1)` | NO | `1` |  |  |
| `closed_message` | `text` | YES | <NULL> |  |  |
| `current_batch` | `int` | NO | `1` |  |  |
| `updated_by_user_id` | `int` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `uniq_recruitment_portal_track` (unique, BTREE): `track`

## `reimbursements`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `reimbursement_code` | `varchar(50)` | NO | <NULL> |  | MUL |
| `billing_source_type` | `enum('instansi','restoran','toko','vendor','lainnya')` | NO | <NULL> |  |  |
| `billing_source_name` | `varchar(255)` | NO | <NULL> |  |  |
| `item_name` | `varchar(255)` | NO | <NULL> |  |  |
| `description` | `text` | YES | <NULL> |  |  |
| `qty` | `int` | YES | `1` |  |  |
| `price` | `decimal(15,2)` | YES | `0.00` |  |  |
| `amount` | `decimal(15,2)` | NO | <NULL> |  |  |
| `receipt_file` | `varchar(255)` | YES | <NULL> |  |  |
| `status` | `enum('draft','submitted','paid','rejected')` | YES | `draft` |  |  |
| `created_by` | `bigint unsigned` | NO | <NULL> |  |  |
| `paid_by` | `bigint unsigned` | YES | <NULL> |  |  |
| `submitted_at` | `datetime` | YES | <NULL> |  |  |
| `paid_at` | `datetime` | YES | <NULL> |  |  |
| `payment_note` | `text` | YES | <NULL> |  |  |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_reimbursement_code` (non-unique, BTREE): `reimbursement_code`
- `PRIMARY` (unique, BTREE): `id`

## `remember_tokens`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `token_hash` | `varchar(255)` | NO | <NULL> |  |  |
| `expired_at` | `datetime` | NO | <NULL> |  |  |
| `created_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `user_id` (non-unique, BTREE): `user_id`

## `resign_requests`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `request_code` | `varchar(50)` | YES | <NULL> |  | UNI |
| `reason_ic` | `text` | YES | <NULL> |  |  |
| `reason_ooc` | `text` | YES | <NULL> |  |  |
| `status` | `enum('pending','approved','rejected')` | NO | `pending` |  | MUL |
| `approved_by` | `int` | YES | <NULL> |  | MUL |
| `approved_at` | `datetime` | YES | <NULL> |  |  |
| `rejection_reason` | `text` | YES | <NULL> |  |  |
| `status_change_reason` | `text` | YES | <NULL> |  |  |
| `status_changed_by` | `int` | YES | <NULL> |  |  |
| `status_changed_at` | `datetime` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_approved_by` (non-unique, BTREE): `approved_by`
- `idx_request_code` (unique, BTREE): `request_code`
- `idx_status` (non-unique, BTREE): `status`
- `idx_user_id` (non-unique, BTREE): `user_id`
- `PRIMARY` (unique, BTREE): `id`
- `request_code` (unique, BTREE): `request_code`

Foreign keys:
- `resign_requests_ibfk_1`: `user_id` → `user_rh`.`id`
- `resign_requests_ibfk_2`: `approved_by` → `user_rh`.`id`

## `restaurant_consumptions`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `consumption_code` | `varchar(50)` | NO | <NULL> |  | UNI |
| `restaurant_id` | `int` | NO | <NULL> |  | MUL |
| `restaurant_name` | `varchar(255)` | NO | <NULL> |  |  |
| `recipient_user_id` | `int` | NO | <NULL> |  | MUL |
| `recipient_name` | `varchar(255)` | NO | <NULL> |  |  |
| `delivery_date` | `date` | NO | <NULL> |  | MUL |
| `delivery_time` | `time` | NO | <NULL> |  |  |
| `packet_count` | `int` | NO | `0` |  |  |
| `price_per_packet` | `decimal(10,2)` | NO | `0.00` |  |  |
| `tax_percentage` | `decimal(5,2)` | NO | `5.00` |  |  |
| `subtotal` | `decimal(10,2)` | NO | `0.00` |  |  |
| `tax_amount` | `decimal(10,2)` | NO | `0.00` |  |  |
| `total_amount` | `decimal(10,2)` | NO | `0.00` |  |  |
| `ktp_file` | `varchar(500)` | YES | <NULL> |  |  |
| `notes` | `text` | YES | <NULL> |  |  |
| `status` | `enum('pending','approved','paid','cancelled')` | NO | `pending` |  | MUL |
| `created_at` | `timestamp` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED | MUL |
| `updated_at` | `timestamp` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |
| `created_by` | `int` | NO | <NULL> |  |  |
| `approved_by` | `int` | YES | <NULL> |  |  |
| `approved_at` | `timestamp` | YES | <NULL> |  |  |
| `paid_by` | `int` | YES | <NULL> |  |  |
| `paid_at` | `timestamp` | YES | <NULL> |  |  |

Indexes:
- `idx_created_at` (non-unique, BTREE): `created_at`
- `idx_delivery_date` (non-unique, BTREE): `delivery_date`
- `idx_recipient_user_id` (non-unique, BTREE): `recipient_user_id`
- `idx_restaurant_id` (non-unique, BTREE): `restaurant_id`
- `idx_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `id`
- `uk_consumption_code` (unique, BTREE): `consumption_code`

## `restaurant_settings`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `restaurant_name` | `varchar(255)` | NO | <NULL> |  | UNI |
| `price_per_packet` | `decimal(10,2)` | NO | `0.00` |  |  |
| `tax_percentage` | `decimal(5,2)` | NO | `5.00` |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  |  |
| `created_at` | `timestamp` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `timestamp` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `uk_restaurant_name` (unique, BTREE): `restaurant_name`

## `salary`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `medic_name` | `varchar(100)` | NO | <NULL> |  | MUL |
| `medic_user_id` | `int` | YES | <NULL> |  |  |
| `medic_jabatan` | `varchar(100)` | YES | <NULL> |  |  |
| `unit_code` | `varchar(20)` | YES | <NULL> |  | MUL |
| `period_start` | `date` | NO | <NULL> |  | MUL |
| `period_end` | `date` | NO | <NULL> |  |  |
| `total_transaksi` | `int` | NO | `0` |  |  |
| `total_item` | `int` | NO | `0` |  |  |
| `total_rupiah` | `int` | NO | `0` |  |  |
| `bonus_40` | `int` | NO | `0` |  |  |
| `status` | `enum('pending','paid')` | NO | `pending` |  | MUL |
| `paid_at` | `datetime` | YES | <NULL> |  |  |
| `paid_by` | `varchar(100)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_period` (non-unique, BTREE): `period_start`, `period_end`
- `idx_salary_unit_code_period_end` (non-unique, BTREE): `unit_code`, `period_end`
- `idx_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_salary` (unique, BTREE): `medic_name`, `period_start`, `period_end`, `unit_code`

## `sales`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `consumer_name` | `varchar(100)` | NO | <NULL> |  |  |
| `consumer_id` | `bigint unsigned` | YES | <NULL> |  |  |
| `medic_name` | `varchar(100)` | NO | <NULL> |  |  |
| `medic_user_id` | `int` | YES | <NULL> |  |  |
| `medic_jabatan` | `varchar(50)` | NO | <NULL> |  |  |
| `unit_code` | `varchar(20)` | YES | <NULL> |  | MUL |
| `package_id` | `int` | NO | <NULL> |  | MUL |
| `package_name` | `varchar(100)` | NO | <NULL> |  |  |
| `price` | `int` | NO | <NULL> |  |  |
| `original_price` | `int` | YES | <NULL> |  |  |
| `cooperation_discount_amount` | `int` | NO | `0` |  |  |
| `qty_bandage` | `int` | NO | `0` |  |  |
| `qty_ifaks` | `int` | NO | `0` |  |  |
| `qty_painkiller` | `int` | NO | `0` |  |  |
| `keterangan` | `text` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `tx_hash` | `char(64)` | NO | <NULL> |  | UNI |
| `identity_id` | `int` | YES | <NULL> |  |  |
| `cooperation_id` | `int` | YES | <NULL> |  |  |
| `cooperation_member_id` | `int` | YES | <NULL> |  |  |
| `cooperation_period_type` | `varchar(20)` | YES | <NULL> |  |  |
| `cooperation_period_key` | `varchar(20)` | YES | <NULL> |  |  |
| `cooperation_claimed_free` | `tinyint(1)` | NO | `0` |  |  |
| `synced_to_sheet` | `tinyint(1)` | NO | `0` |  |  |

Indexes:
- `fk_sales_package` (non-unique, BTREE): `package_id`
- `idx_sales_unit_code_created_at` (non-unique, BTREE): `unit_code`, `created_at`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_tx_hash` (unique, BTREE): `tx_hash`

Foreign keys:
- `fk_sales_package`: `package_id` → `packages`.`id`

## `secretary_confidential_letter_attachments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `letter_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `file_name` | `varchar(255)` | YES | <NULL> |  |  |
| `extracted_text` | `mediumtext` | YES | <NULL> |  |  |
| `extraction_status` | `enum('pending','done','unsupported','failed','manual')` | NO | `pending` |  |  |
| `sort_order` | `int` | NO | `1` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_secretary_confidential_letter_attachments_letter` (non-unique, BTREE): `letter_id`
- `idx_secretary_confidential_letter_attachments_sort` (non-unique, BTREE): `letter_id`, `sort_order`, `id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_secretary_confidential_letter_attachments_letter`: `letter_id` → `secretary_confidential_letters`.`id`

## `secretary_confidential_letters`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `owner_division` | `varchar(120)` | NO | <NULL> |  | MUL |
| `register_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `reference_number` | `varchar(120)` | NO | <NULL> |  |  |
| `letter_direction` | `enum('incoming','outgoing')` | NO | `incoming` |  |  |
| `subject` | `varchar(200)` | NO | <NULL> |  |  |
| `counterparty_name` | `varchar(180)` | NO | <NULL> |  |  |
| `confidentiality_level` | `enum('confidential','secret','top_secret')` | NO | `confidential` |  | MUL |
| `letter_date` | `date` | NO | <NULL> |  | MUL |
| `status` | `enum('logged','sealed','distributed','archived')` | NO | `logged` |  | MUL |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `fk_secretary_confidential_letters_created_by` (non-unique, BTREE): `created_by`
- `fk_secretary_confidential_letters_updated_by` (non-unique, BTREE): `updated_by`
- `idx_secretary_confidential_letters_date` (non-unique, BTREE): `letter_date`
- `idx_secretary_confidential_letters_level` (non-unique, BTREE): `confidentiality_level`
- `idx_secretary_confidential_letters_owner_division` (non-unique, BTREE): `owner_division`
- `idx_secretary_confidential_letters_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_secretary_confidential_letters_code` (unique, BTREE): `register_code`

Foreign keys:
- `fk_secretary_confidential_letters_created_by`: `created_by` → `user_rh`.`id`
- `fk_secretary_confidential_letters_updated_by`: `updated_by` → `user_rh`.`id`

## `secretary_file_record_attachments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `record_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `file_name` | `varchar(255)` | YES | <NULL> |  |  |
| `extracted_text` | `mediumtext` | YES | <NULL> |  | MUL |
| `extraction_status` | `enum('pending','done','unsupported','failed','manual')` | NO | `pending` |  |  |
| `sort_order` | `int` | NO | `1` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `ftx_secretary_file_record_attachments_text` (non-unique, FULLTEXT): `extracted_text`
- `idx_secretary_file_record_attachments_record` (non-unique, BTREE): `record_id`
- `idx_secretary_file_record_attachments_sort` (non-unique, BTREE): `record_id`, `sort_order`, `id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_secretary_file_record_attachments_record`: `record_id` → `secretary_file_records`.`id`

## `secretary_file_records`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `owner_division` | `varchar(120)` | NO | <NULL> |  | MUL |
| `file_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `file_category` | `enum('proposal','cooperation','contract','report','other')` | NO | `other` |  | MUL |
| `reference_number` | `varchar(120)` | NO | <NULL> |  | MUL |
| `title` | `varchar(200)` | NO | <NULL> |  |  |
| `counterparty_name` | `varchar(180)` | NO | <NULL> |  | MUL |
| `document_date` | `date` | NO | <NULL> |  | MUL |
| `document_time` | `time` | YES | <NULL> |  |  |
| `status` | `enum('draft','review','active','paid','archived')` | NO | `draft` |  | MUL |
| `keywords` | `varchar(255)` | YES | <NULL> |  |  |
| `description` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `paid_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |
| `paid_at` | `datetime` | YES | <NULL> |  | MUL |

Indexes:
- `fk_secretary_file_records_created_by` (non-unique, BTREE): `created_by`
- `fk_secretary_file_records_updated_by` (non-unique, BTREE): `updated_by`
- `idx_secretary_file_records_category` (non-unique, BTREE): `file_category`
- `idx_secretary_file_records_counterparty` (non-unique, BTREE): `counterparty_name`
- `idx_secretary_file_records_date` (non-unique, BTREE): `document_date`
- `idx_secretary_file_records_owner_division` (non-unique, BTREE): `owner_division`
- `idx_secretary_file_records_paid_at` (non-unique, BTREE): `paid_at`
- `idx_secretary_file_records_paid_by` (non-unique, BTREE): `paid_by`
- `idx_secretary_file_records_reference` (non-unique, BTREE): `reference_number`
- `idx_secretary_file_records_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_secretary_file_records_code` (unique, BTREE): `file_code`

Foreign keys:
- `fk_secretary_file_records_created_by`: `created_by` → `user_rh`.`id`
- `fk_secretary_file_records_paid_by`: `paid_by` → `user_rh`.`id`
- `fk_secretary_file_records_updated_by`: `updated_by` → `user_rh`.`id`

## `secretary_internal_coordination_attachments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `coordination_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `file_name` | `varchar(255)` | YES | <NULL> |  |  |
| `extracted_text` | `mediumtext` | YES | <NULL> |  | MUL |
| `extraction_status` | `enum('pending','done','unsupported','failed','manual')` | NO | `pending` |  |  |
| `sort_order` | `int` | NO | `1` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `ftx_secretary_internal_coordination_attachments_text` (non-unique, FULLTEXT): `extracted_text`
- `idx_secretary_internal_coordination_attachments_coordination` (non-unique, BTREE): `coordination_id`
- `idx_secretary_internal_coordination_attachments_sort` (non-unique, BTREE): `coordination_id`, `sort_order`, `id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_secretary_internal_coordination_attachments_coordination`: `coordination_id` → `secretary_internal_coordinations`.`id`

## `secretary_internal_coordinations`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `owner_division` | `varchar(120)` | NO | <NULL> |  | MUL |
| `coordination_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `title` | `varchar(180)` | NO | <NULL> |  |  |
| `division_scope` | `varchar(120)` | NO | <NULL> |  |  |
| `host_user_id` | `int` | NO | <NULL> |  | MUL |
| `coordination_date` | `date` | NO | <NULL> |  | MUL |
| `start_time` | `time` | NO | <NULL> |  |  |
| `status` | `enum('draft','scheduled','done','cancelled')` | NO | `draft` |  | MUL |
| `summary_notes` | `text` | YES | <NULL> |  |  |
| `follow_up_notes` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `fk_secretary_internal_coordinations_created_by` (non-unique, BTREE): `created_by`
- `fk_secretary_internal_coordinations_updated_by` (non-unique, BTREE): `updated_by`
- `idx_secretary_internal_coordinations_date` (non-unique, BTREE): `coordination_date`
- `idx_secretary_internal_coordinations_host` (non-unique, BTREE): `host_user_id`
- `idx_secretary_internal_coordinations_owner_division` (non-unique, BTREE): `owner_division`
- `idx_secretary_internal_coordinations_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_secretary_internal_coordinations_code` (unique, BTREE): `coordination_code`

Foreign keys:
- `fk_secretary_internal_coordinations_created_by`: `created_by` → `user_rh`.`id`
- `fk_secretary_internal_coordinations_host`: `host_user_id` → `user_rh`.`id`
- `fk_secretary_internal_coordinations_updated_by`: `updated_by` → `user_rh`.`id`

## `secretary_visit_agenda_attachments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `agenda_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `file_path` | `varchar(255)` | NO | <NULL> |  |  |
| `file_name` | `varchar(255)` | YES | <NULL> |  |  |
| `extracted_text` | `mediumtext` | YES | <NULL> |  | MUL |
| `extraction_status` | `enum('pending','done','unsupported','failed','manual')` | NO | `pending` |  |  |
| `sort_order` | `int` | NO | `1` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `ftx_secretary_visit_agenda_attachments_text` (non-unique, FULLTEXT): `extracted_text`
- `idx_secretary_visit_agenda_attachments_agenda` (non-unique, BTREE): `agenda_id`
- `idx_secretary_visit_agenda_attachments_sort` (non-unique, BTREE): `agenda_id`, `sort_order`, `id`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_secretary_visit_agenda_attachments_agenda`: `agenda_id` → `secretary_visit_agendas`.`id`

## `secretary_visit_agendas`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `owner_division` | `varchar(120)` | NO | <NULL> |  | MUL |
| `agenda_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `visitor_name` | `varchar(160)` | NO | <NULL> |  |  |
| `origin_name` | `varchar(160)` | YES | <NULL> |  |  |
| `visit_purpose` | `text` | NO | <NULL> |  |  |
| `visit_date` | `date` | NO | <NULL> |  | MUL |
| `visit_time` | `time` | NO | <NULL> |  |  |
| `location` | `varchar(180)` | NO | <NULL> |  |  |
| `pic_user_id` | `int` | NO | <NULL> |  | MUL |
| `status` | `enum('scheduled','ongoing','completed','cancelled')` | NO | `scheduled` |  | MUL |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `fk_secretary_visit_agendas_created_by` (non-unique, BTREE): `created_by`
- `fk_secretary_visit_agendas_updated_by` (non-unique, BTREE): `updated_by`
- `idx_secretary_visit_agendas_date` (non-unique, BTREE): `visit_date`
- `idx_secretary_visit_agendas_owner_division` (non-unique, BTREE): `owner_division`
- `idx_secretary_visit_agendas_pic` (non-unique, BTREE): `pic_user_id`
- `idx_secretary_visit_agendas_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_secretary_visit_agendas_code` (unique, BTREE): `agenda_code`

Foreign keys:
- `fk_secretary_visit_agendas_created_by`: `created_by` → `user_rh`.`id`
- `fk_secretary_visit_agendas_pic`: `pic_user_id` → `user_rh`.`id`
- `fk_secretary_visit_agendas_updated_by`: `updated_by` → `user_rh`.`id`

## `sertifikat_heli_registrations`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  |  |
| `settings_id` | `int` | YES | <NULL> |  | MUL |
| `user_name` | `varchar(255)` | NO | <NULL> |  |  |
| `user_jabatan` | `varchar(100)` | NO | <NULL> |  |  |
| `user_division` | `varchar(100)` | YES | <NULL> |  |  |
| `registered_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED | MUL |
| `status` | `enum('registered','approved','rejected','cancelled')` | YES | `registered` |  | MUL |
| `cancellation_reason` | `text` | YES | <NULL> |  |  |
| `cancelled_at` | `datetime` | YES | <NULL> |  |  |

Indexes:
- `idx_registered_at` (non-unique, BTREE): `registered_at`
- `idx_settings_id` (non-unique, BTREE): `settings_id`
- `idx_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `id`

## `sertifikat_heli_settings`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `start_datetime` | `datetime` | NO | <NULL> |  | MUL |
| `end_datetime` | `datetime` | NO | <NULL> |  | MUL |
| `max_slots` | `int` | NO | `10` |  |  |
| `min_jabatan` | `varchar(100)` | YES | <NULL> |  |  |
| `created_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `timestamp` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_end_datetime` (non-unique, BTREE): `end_datetime`
- `idx_start_datetime` (non-unique, BTREE): `start_datetime`
- `PRIMARY` (unique, BTREE): `id`

## `specialist_authorizations`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `authorization_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `specialty_name` | `varchar(150)` | NO | <NULL> |  |  |
| `privilege_scope` | `text` | NO | <NULL> |  |  |
| `effective_date` | `date` | NO | <NULL> |  | MUL |
| `expiry_date` | `date` | YES | <NULL> |  |  |
| `status` | `enum('active','expired','revoked')` | NO | `active` |  | MUL |
| `assessment_id` | `bigint unsigned` | YES | <NULL> |  | MUL |
| `approved_by` | `int` | YES | <NULL> |  | MUL |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `fk_specialist_authorizations_approved_by` (non-unique, BTREE): `approved_by`
- `fk_specialist_authorizations_created_by` (non-unique, BTREE): `created_by`
- `fk_specialist_authorizations_updated_by` (non-unique, BTREE): `updated_by`
- `idx_specialist_authorizations_assessment` (non-unique, BTREE): `assessment_id`
- `idx_specialist_authorizations_dates` (non-unique, BTREE): `effective_date`, `expiry_date`
- `idx_specialist_authorizations_status` (non-unique, BTREE): `status`
- `idx_specialist_authorizations_user` (non-unique, BTREE): `user_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_specialist_authorizations_code` (unique, BTREE): `authorization_code`

Foreign keys:
- `fk_specialist_authorizations_approved_by`: `approved_by` → `user_rh`.`id`
- `fk_specialist_authorizations_assessment`: `assessment_id` → `specialist_promotion_assessments`.`id`
- `fk_specialist_authorizations_created_by`: `created_by` → `user_rh`.`id`
- `fk_specialist_authorizations_updated_by`: `updated_by` → `user_rh`.`id`
- `fk_specialist_authorizations_user`: `user_id` → `user_rh`.`id`

## `specialist_promotion_assessments`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `assessment_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `promotion_request_id` | `bigint unsigned` | NO | <NULL> |  | UNI |
| `assessed_user_id` | `int` | NO | <NULL> |  | MUL |
| `assessor_user_id` | `int` | NO | <NULL> |  | MUL |
| `clinical_score` | `int` | NO | `0` |  |  |
| `training_score` | `int` | NO | `0` |  |  |
| `readiness_score` | `int` | NO | `0` |  |  |
| `total_score` | `int` | NO | `0` |  |  |
| `recommendation` | `enum('recommended','follow_up_required','not_recommended')` | NO | `follow_up_required` |  | MUL |
| `notes` | `text` | YES | <NULL> |  |  |
| `assessed_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_specialist_promotion_assessments_assessor` (non-unique, BTREE): `assessor_user_id`
- `idx_specialist_promotion_assessments_recommendation` (non-unique, BTREE): `recommendation`
- `idx_specialist_promotion_assessments_user` (non-unique, BTREE): `assessed_user_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_specialist_promotion_assessments_code` (unique, BTREE): `assessment_code`
- `uniq_specialist_promotion_assessments_request` (unique, BTREE): `promotion_request_id`

Foreign keys:
- `fk_specialist_promotion_assessments_assessor`: `assessor_user_id` → `user_rh`.`id`
- `fk_specialist_promotion_assessments_request`: `promotion_request_id` → `position_promotion_requests`.`id`
- `fk_specialist_promotion_assessments_user`: `assessed_user_id` → `user_rh`.`id`

## `specialist_training_records`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `training_code` | `varchar(100)` | NO | <NULL> |  | UNI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `training_name` | `varchar(180)` | NO | <NULL> |  |  |
| `provider_name` | `varchar(180)` | YES | <NULL> |  |  |
| `category` | `varchar(100)` | NO | <NULL> |  |  |
| `certificate_number` | `varchar(120)` | YES | <NULL> |  |  |
| `start_date` | `date` | NO | <NULL> |  | MUL |
| `end_date` | `date` | YES | <NULL> |  |  |
| `status` | `enum('planned','ongoing','completed','expired')` | NO | `planned` |  | MUL |
| `notes` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | NO | <NULL> |  | MUL |
| `updated_by` | `int` | YES | <NULL> |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `fk_specialist_training_records_created_by` (non-unique, BTREE): `created_by`
- `fk_specialist_training_records_updated_by` (non-unique, BTREE): `updated_by`
- `idx_specialist_training_records_dates` (non-unique, BTREE): `start_date`, `end_date`
- `idx_specialist_training_records_status` (non-unique, BTREE): `status`
- `idx_specialist_training_records_user` (non-unique, BTREE): `user_id`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_specialist_training_records_code` (unique, BTREE): `training_code`

Foreign keys:
- `fk_specialist_training_records_created_by`: `created_by` → `user_rh`.`id`
- `fk_specialist_training_records_updated_by`: `updated_by` → `user_rh`.`id`
- `fk_specialist_training_records_user`: `user_id` → `user_rh`.`id`

## `system_ai_prompt_templates`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `feature_key` | `varchar(100)` | NO | <NULL> |  | MUL |
| `title` | `varchar(150)` | NO | <NULL> |  |  |
| `system_prompt` | `mediumtext` | YES | <NULL> |  |  |
| `user_prompt_template` | `longtext` | YES | <NULL> |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  | MUL |
| `version_label` | `varchar(50)` | NO | `v1` |  |  |
| `created_by` | `int` | YES | <NULL> |  |  |
| `updated_by` | `int` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_system_ai_prompt_templates_active` (non-unique, BTREE): `is_active`
- `idx_system_ai_prompt_templates_feature` (non-unique, BTREE): `feature_key`
- `PRIMARY` (unique, BTREE): `id`

## `system_ai_request_logs`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint` | NO | <NULL> | auto_increment | PRI |
| `feature_key` | `varchar(100)` | NO | <NULL> |  | MUL |
| `provider` | `varchar(50)` | NO | `gemini` |  | MUL |
| `model_name` | `varchar(100)` | NO | <NULL> |  |  |
| `request_hash` | `char(64)` | NO | <NULL> |  |  |
| `request_payload` | `mediumtext` | YES | <NULL> |  |  |
| `response_payload` | `mediumtext` | YES | <NULL> |  |  |
| `prompt_tokens` | `int` | YES | <NULL> |  |  |
| `response_tokens` | `int` | YES | <NULL> |  |  |
| `total_tokens` | `int` | YES | <NULL> |  |  |
| `usage_estimated` | `tinyint(1)` | NO | `0` |  |  |
| `http_status` | `int` | YES | <NULL> |  |  |
| `latency_ms` | `int` | YES | <NULL> |  |  |
| `success_flag` | `tinyint(1)` | NO | `0` |  | MUL |
| `error_message` | `text` | YES | <NULL> |  |  |
| `created_by` | `int` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED | MUL |

Indexes:
- `idx_system_ai_request_logs_created_at` (non-unique, BTREE): `created_at`
- `idx_system_ai_request_logs_feature` (non-unique, BTREE): `feature_key`
- `idx_system_ai_request_logs_provider` (non-unique, BTREE): `provider`
- `idx_system_ai_request_logs_success` (non-unique, BTREE): `success_flag`
- `PRIMARY` (unique, BTREE): `id`

## `system_ai_request_queue`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `job_type` | `varchar(80)` | NO | <NULL> |  |  |
| `requester_id` | `int` | NO | <NULL> |  | MUL |
| `feature_label` | `varchar(150)` | NO | <NULL> |  |  |
| `references_json` | `mediumtext` | NO | <NULL> |  |  |
| `result_json` | `longtext` | YES | <NULL> |  |  |
| `status` | `enum('queued','running','completed','failed')` | NO | `queued` |  | MUL |
| `dedupe_key` | `char(64)` | NO | <NULL> |  |  |
| `active_dedupe_key` | `char(64)` | YES | <NULL> |  | UNI |
| `error_message` | `text` | YES | <NULL> |  |  |
| `worker_slot` | `tinyint unsigned` | YES | <NULL> |  |  |
| `queued_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `started_at` | `datetime` | YES | <NULL> |  |  |
| `completed_at` | `datetime` | YES | <NULL> |  |  |
| `lease_expires_at` | `datetime` | YES | <NULL> |  |  |

Indexes:
- `idx_ai_queue_fifo` (non-unique, BTREE): `status`, `queued_at`, `id`
- `idx_ai_queue_lease` (non-unique, BTREE): `status`, `lease_expires_at`
- `idx_ai_queue_requester_status` (non-unique, BTREE): `requester_id`, `status`
- `idx_ai_queue_retention` (non-unique, BTREE): `status`, `completed_at`
- `PRIMARY` (unique, BTREE): `id`
- `uq_ai_queue_active_dedupe` (unique, BTREE): `active_dedupe_key`

## `system_ai_settings`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `provider` | `varchar(50)` | NO | `gemini` |  | MUL |
| `is_enabled` | `tinyint(1)` | NO | `1` |  | MUL |
| `gemini_api_key` | `text` | YES | <NULL> |  |  |
| `custom_provider` | `varchar(100)` | NO | `OpenAI-Compatible` |  |  |
| `custom_api_key` | `text` | YES | <NULL> |  |  |
| `custom_base_url` | `varchar(255)` | YES | <NULL> |  |  |
| `custom_default_model` | `varchar(100)` | YES | <NULL> |  |  |
| `gemini_base_url` | `varchar(255)` | NO | `https://generativelanguage.googleapis.com/v1beta` |  |  |
| `default_model` | `varchar(100)` | NO | `gemini-2.5-flash` |  |  |
| `summary_model` | `varchar(100)` | NO | `gemini-2.5-flash` |  |  |
| `interview_question_model` | `varchar(100)` | NO | `gemini-2.5-flash` |  |  |
| `criteria_scoring_model` | `varchar(100)` | NO | `gemini-2.5-flash` |  |  |
| `temperature` | `decimal(4,2)` | NO | `0.40` |  |  |
| `top_p` | `decimal(4,2)` | NO | `0.95` |  |  |
| `top_k` | `int` | NO | `40` |  |  |
| `max_output_tokens` | `int` | NO | `2048` |  |  |
| `timeout_seconds` | `int` | NO | `30` |  |  |
| `daily_request_limit` | `int` | NO | `200` |  |  |
| `ai_max_concurrent_requests` | `tinyint unsigned` | NO | `1` |  |  |
| `ai_max_queue_size` | `smallint unsigned` | NO | `50` |  |  |
| `created_by` | `int` | YES | <NULL> |  |  |
| `updated_by` | `int` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_system_ai_settings_enabled` (non-unique, BTREE): `is_enabled`
- `idx_system_ai_settings_provider` (non-unique, BTREE): `provider`
- `PRIMARY` (unique, BTREE): `id`

## `training_group_members`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `group_id` | `int` | NO | <NULL> |  | MUL |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `member_role` | `enum('trainee','mentor')` | NO | <NULL> |  | MUL |
| `assignment_source` | `enum('generated','auto_online_fill','manual_manager')` | NO | `generated` |  |  |
| `is_active` | `tinyint(1)` | NO | `1` |  |  |
| `assigned_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `unassigned_at` | `datetime` | YES | <NULL> |  |  |
| `notes` | `text` | YES | <NULL> |  |  |

Indexes:
- `idx_training_group_members_role` (non-unique, BTREE): `member_role`, `is_active`
- `idx_training_group_members_user_active` (non-unique, BTREE): `user_id`, `is_active`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_training_group_member_active` (unique, BTREE): `group_id`, `user_id`, `member_role`, `is_active`

Foreign keys:
- `fk_training_group_members_group`: `group_id` → `training_groups`.`id`
- `fk_training_group_members_user`: `user_id` → `user_rh`.`id`

## `training_groups`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `unit_code` | `varchar(20)` | NO | `roxwood` |  | MUL |
| `batch` | `int` | NO | <NULL> |  |  |
| `group_code` | `varchar(30)` | NO | <NULL> |  |  |
| `group_name` | `varchar(150)` | NO | <NULL> |  |  |
| `group_philosophy` | `text` | YES | <NULL> |  |  |
| `mentor_summary` | `text` | YES | <NULL> |  |  |
| `target_member_count` | `int` | NO | `1` |  |  |
| `generated_by` | `int` | YES | <NULL> |  | MUL |
| `status` | `enum('active','closed')` | NO | `active` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_training_groups_generated_by` (non-unique, BTREE): `generated_by`
- `idx_training_groups_unit_batch` (non-unique, BTREE): `unit_code`, `batch`, `status`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_training_groups_generated_by`: `generated_by` → `user_rh`.`id`

## `training_user_availability`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `user_id` | `int` | NO | <NULL> |  | PRI |
| `status` | `enum('online','offline')` | NO | `offline` |  |  |
| `last_activity_at` | `datetime` | YES | <NULL> |  |  |
| `last_confirm_at` | `datetime` | YES | <NULL> |  |  |
| `current_session_number` | `int` | NO | `0` |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `PRIMARY` (unique, BTREE): `user_id`

Foreign keys:
- `fk_training_user_availability_user`: `user_id` → `user_rh`.`id`

## `training_user_availability_sessions`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `session_number` | `int` | NO | `1` |  |  |
| `session_start` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `session_end` | `datetime` | YES | <NULL> |  |  |
| `duration_seconds` | `int` | YES | <NULL> |  |  |
| `end_reason` | `varchar(50)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_training_availability_sessions_user_number` (non-unique, BTREE): `user_id`, `session_number`
- `idx_training_availability_sessions_user_open` (non-unique, BTREE): `user_id`, `session_end`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_training_user_availability_sessions_user`: `user_id` → `user_rh`.`id`

## `user_ai_settings`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | UNI |
| `gemini_api_key` | `varchar(255)` | NO | <NULL> |  |  |
| `gemini_base_url` | `varchar(255)` | NO | `https://generativelanguage.googleapis.com/v1beta` |  |  |
| `default_model` | `varchar(100)` | NO | `gemini-2.5-flash` |  |  |
| `groq_api_key` | `varchar(255)` | YES | <NULL> |  |  |
| `groq_default_model` | `varchar(100)` | NO | `openai/gpt-oss-120b` |  |  |
| `custom_provider` | `varchar(100)` | YES | <NULL> |  |  |
| `custom_api_key` | `varchar(255)` | YES | <NULL> |  |  |
| `custom_base_url` | `varchar(255)` | YES | <NULL> |  |  |
| `custom_default_model` | `varchar(100)` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `uniq_user_ai_settings_user` (unique, BTREE): `user_id`

## `user_farmasi_force_logs`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `target_user_id` | `int` | NO | <NULL> |  | MUL |
| `forced_by_user_id` | `int` | NO | <NULL> |  | MUL |
| `reason` | `text` | NO | <NULL> |  |  |
| `forced_at` | `datetime` | NO | <NULL> |  |  |
| `created_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `forced_by_user_id` (non-unique, BTREE): `forced_by_user_id`
- `PRIMARY` (unique, BTREE): `id`
- `target_user_id` (non-unique, BTREE): `target_user_id`

## `user_farmasi_notifications`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `type` | `varchar(50)` | NO | <NULL> |  | MUL |
| `message` | `varchar(255)` | NO | <NULL> |  |  |
| `is_read` | `tinyint(1)` | NO | `0` |  | MUL |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `idx_is_read` (non-unique, BTREE): `is_read`
- `idx_type` (non-unique, BTREE): `type`
- `idx_user_id` (non-unique, BTREE): `user_id`
- `PRIMARY` (unique, BTREE): `id`

## `user_farmasi_sessions`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `medic_name` | `varchar(100)` | NO | <NULL> |  |  |
| `medic_jabatan` | `varchar(100)` | YES | <NULL> |  |  |
| `session_start` | `datetime` | NO | <NULL> |  | MUL |
| `session_end` | `datetime` | YES | <NULL> |  |  |
| `duration_seconds` | `int` | YES | <NULL> |  |  |
| `end_reason` | `enum('manual_offline','auto_offline','force_offline','system')` | YES | <NULL> |  | MUL |
| `ended_by_user_id` | `int` | YES | <NULL> |  |  |
| `created_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |
| `session_number` | `int` | YES | `1` |  |  |

Indexes:
- `idx_end_reason` (non-unique, BTREE): `end_reason`
- `idx_session_range` (non-unique, BTREE): `session_start`, `session_end`
- `idx_user_date` (non-unique, BTREE): `user_id`, `session_start`
- `PRIMARY` (unique, BTREE): `id`

Foreign keys:
- `fk_session_user`: `user_id` → `user_rh`.`id`

## `user_farmasi_status`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `user_id` | `int` | NO | <NULL> |  | PRI |
| `status` | `enum('online','offline')` | NO | `offline` |  | MUL |
| `last_activity_at` | `datetime` | NO | <NULL> |  | MUL |
| `last_confirm_at` | `datetime` | YES | <NULL> |  |  |
| `auto_offline_at` | `datetime` | YES | <NULL> |  |  |
| `created_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |
| `current_session_number` | `int` | YES | `0` |  |  |

Indexes:
- `idx_last_activity` (non-unique, BTREE): `last_activity_at`
- `idx_status` (non-unique, BTREE): `status`
- `PRIMARY` (unique, BTREE): `user_id`

## `user_inbox`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  |  |
| `title` | `varchar(150)` | NO | <NULL> |  |  |
| `message` | `mediumtext` | NO | <NULL> |  |  |
| `type` | `varchar(50)` | YES | <NULL> |  |  |
| `is_read` | `tinyint(1)` | YES | `0` |  |  |
| `created_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`

## `user_inbox_state`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `bigint unsigned` | NO | <NULL> |  | MUL |
| `item_type` | `varchar(32)` | NO | <NULL> |  | MUL |
| `item_id` | `bigint unsigned` | NO | <NULL> |  |  |
| `is_read` | `tinyint(1)` | NO | `0` |  |  |
| `is_deleted` | `tinyint(1)` | NO | `0` |  |  |
| `read_at` | `datetime` | YES | <NULL> |  |  |
| `deleted_at` | `datetime` | YES | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |

Indexes:
- `idx_user_inbox_state_item` (non-unique, BTREE): `item_type`, `item_id`
- `idx_user_inbox_state_user` (non-unique, BTREE): `user_id`, `is_deleted`, `is_read`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_user_inbox_state` (unique, BTREE): `user_id`, `item_type`, `item_id`

## `user_push_subscriptions`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `endpoint` | `varchar(512)` | NO | <NULL> |  |  |
| `p256dh` | `text` | NO | <NULL> |  |  |
| `auth` | `text` | NO | <NULL> |  |  |
| `created_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | YES | <NULL> |  |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `uniq_user_endpoint` (unique, BTREE): `user_id`, `endpoint`

## `user_rh`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `int` | NO | <NULL> | auto_increment | PRI |
| `full_name` | `varchar(100)` | NO | <NULL> |  | UNI |
| `citizen_id` | `varchar(30)` | YES | <NULL> |  |  |
| `tanggal_lahir_ic` | `date` | YES | <NULL> |  |  |
| `no_hp_ic` | `varchar(20)` | YES | <NULL> |  |  |
| `jenis_kelamin` | `enum('Laki-laki','Perempuan')` | YES | <NULL> |  |  |
| `pin` | `varchar(255)` | NO | <NULL> |  |  |
| `api_token` | `varchar(64)` | YES | <NULL> |  | UNI |
| `role` | `enum('Staff','Interviewer & Trainer','Probation Manager','Staff Manager','Manager','Assisten Manager','Lead Manager','Head Manager','Vice Director','Director')` | NO | `Staff` |  |  |
| `division` | `varchar(150)` | YES | <NULL> |  |  |
| `unit_code` | `varchar(20)` | YES | <NULL> |  | MUL |
| `can_view_all_units` | `tinyint(1)` | YES | <NULL> |  |  |
| `batch` | `int` | YES | <NULL> |  |  |
| `kode_nomor_induk_rs` | `varchar(30)` | YES | <NULL> |  |  |
| `position` | `varchar(100)` | YES | <NULL> |  |  |
| `specialist_degrees` | `varchar(255)` | YES | <NULL> |  |  |
| `tanggal_masuk` | `date` | YES | <NULL> |  |  |
| `tanggal_naik_paramedic` | `date` | YES | <NULL> |  |  |
| `tanggal_naik_co_asst` | `date` | YES | <NULL> |  |  |
| `tanggal_naik_dokter` | `date` | YES | <NULL> |  |  |
| `tanggal_naik_dokter_spesialis` | `date` | YES | <NULL> |  |  |
| `tanggal_join_manager` | `date` | YES | <NULL> |  |  |
| `file_ktp` | `varchar(255)` | YES | <NULL> |  |  |
| `file_sim` | `varchar(255)` | YES | <NULL> |  |  |
| `file_kta` | `varchar(255)` | YES | <NULL> |  |  |
| `file_skb` | `varchar(255)` | YES | <NULL> |  |  |
| `file_kontrak_kerja` | `varchar(255)` | YES | <NULL> |  |  |
| `sertifikat_heli` | `varchar(255)` | YES | <NULL> |  |  |
| `tanggal_dikeluarkan_sertifikat_heli` | `date` | YES | <NULL> |  |  |
| `sertifikat_heli_valid_from` | `date` | YES | <NULL> |  |  |
| `sertifikat_heli_valid_until` | `date` | YES | <NULL> |  |  |
| `sertifikat_operasi` | `varchar(255)` | YES | <NULL> |  |  |
| `sertifikat_pelatihan` | `varchar(255)` | YES | <NULL> |  |  |
| `file_visum` | `varchar(255)` | YES | <NULL> |  |  |
| `tanggal_dikeluarkan_sertifikat_operasi` | `date` | YES | <NULL> |  |  |
| `sertifikat_operasi_plastik` | `varchar(255)` | YES | <NULL> |  |  |
| `tanggal_dikeluarkan_sertifikat_operasi_plastik` | `date` | YES | <NULL> |  |  |
| `sertifikat_operasi_kecil` | `varchar(255)` | YES | <NULL> |  |  |
| `tanggal_dikeluarkan_sertifikat_operasi_kecil` | `date` | YES | <NULL> |  |  |
| `sertifikat_operasi_besar` | `varchar(255)` | YES | <NULL> |  |  |
| `tanggal_dikeluarkan_sertifikat_operasi_besar` | `date` | YES | <NULL> |  |  |
| `sertifikat_class_co_asst` | `varchar(255)` | YES | <NULL> |  |  |
| `tanggal_dikeluarkan_sertifikat_class_co_asst` | `date` | YES | <NULL> |  |  |
| `sertifikat_class_paramedic` | `varchar(255)` | YES | <NULL> |  |  |
| `tanggal_dikeluarkan_sertifikat_class_paramedic` | `date` | YES | <NULL> |  |  |
| `dokumen_lainnya` | `text` | YES | <NULL> |  |  |
| `documents_verified_hash` | `char(64)` | YES | <NULL> |  |  |
| `documents_verified_at` | `datetime` | YES | <NULL> |  |  |
| `documents_verified_by` | `int` | YES | <NULL> |  |  |
| `is_verified` | `tinyint(1)` | NO | `0` |  |  |
| `created_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |
| `updated_at` | `datetime` | YES | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED on update CURRENT_TIMESTAMP |  |
| `is_active` | `tinyint(1)` | NO | `1` |  |  |
| `resign_reason` | `text` | YES | <NULL> |  |  |
| `resigned_by` | `int` | YES | <NULL> |  |  |
| `resigned_at` | `datetime` | YES | <NULL> |  |  |
| `reactivated_at` | `datetime` | YES | <NULL> |  |  |
| `reactivated_by` | `int` | YES | <NULL> |  |  |
| `reactivated_note` | `text` | YES | <NULL> |  |  |
| `cuti_start_date` | `date` | YES | <NULL> |  | MUL |
| `cuti_end_date` | `date` | YES | <NULL> |  |  |
| `cuti_days_total` | `int` | YES | <NULL> |  |  |
| `cuti_original_days` | `int` | YES | <NULL> |  |  |
| `cuti_status` | `enum('active','inactive')` | YES | <NULL> |  | MUL |
| `cuti_approved_by` | `int` | YES | <NULL> |  |  |
| `cuti_approved_at` | `datetime` | YES | <NULL> |  |  |
| `cuti_ended_at` | `datetime` | YES | <NULL> |  | MUL |
| `cuti_ended_by` | `int` | YES | <NULL> |  |  |
| `last_farmasi_web_login_at` | `datetime` | YES | <NULL> |  | MUL |

Indexes:
- `api_token` (unique, BTREE): `api_token`
- `idx_cuti_dates` (non-unique, BTREE): `cuti_start_date`, `cuti_end_date`
- `idx_cuti_ended_at` (non-unique, BTREE): `cuti_ended_at`
- `idx_cuti_status` (non-unique, BTREE): `cuti_status`
- `idx_user_rh_farmasi_web_login` (non-unique, BTREE): `last_farmasi_web_login_at`
- `idx_user_rh_unit_code` (non-unique, BTREE): `unit_code`
- `PRIMARY` (unique, BTREE): `id`
- `uniq_user_name` (unique, BTREE): `full_name`

## `work_anniversary_greetings`

| Column | Type | Nullable | Default | Extra | Key |
| --- | --- | --- | --- | --- | --- |
| `id` | `bigint unsigned` | NO | <NULL> | auto_increment | PRI |
| `user_id` | `int` | NO | <NULL> |  | MUL |
| `anniversary_year` | `smallint` | NO | <NULL> |  |  |
| `greeting` | `text` | NO | <NULL> |  |  |
| `created_at` | `datetime` | NO | `CURRENT_TIMESTAMP` | DEFAULT_GENERATED |  |

Indexes:
- `PRIMARY` (unique, BTREE): `id`
- `uq_work_anniversary_user_year` (unique, BTREE): `user_id`, `anniversary_year`

## Views

- None

## Triggers

- None
