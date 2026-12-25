// Director fixture in qa-live-chat-browser.sh has no division.
const denied = new Set([
    'roxy-monitoring', 'medical-center-monitoring', 'ai-settings', 'api-controls',
    'storage-audit', 'deployment-monitoring', 'database-tools',
    'cooperation-settings', 'cooperation-history', 'heli-certificates', 'consumer-blacklist',
    'leave-history', 'reduction-requests', 'reduction-reviews', 'reduction-settings',
    'specialist-medics', 'specialist-operations', 'specialist-training', 'specialist-assessments',
    'specialist-authorizations', 'secretary/files', 'secretary/visits', 'secretary/coordination',
    'secretary/confidential',
    // Rust requires a recognized division for letters and Programmer Roxwood for sheet settings.
    'letter-registry', 'letter-monitoring', 'spreadsheet-settings',
].map(path => '/dashboard/' + path));

module.exports = denied;
if (require.main === module) {
    const { main } = require('./qa-live-migration-pages.cjs');
    process.env.QA_EXPECTED_DENIED = [...denied].join(',');
    main().catch(error => { console.error(error.message); process.exitCode = 1; });
}
