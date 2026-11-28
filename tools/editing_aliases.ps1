<#
.SYNOPSIS
    The controls Notepad++'s preference.rc names, and the MacPad++ setting each
    one governs.

.DESCRIPTION
    The verifier joins a control to the app by two routes: a Settings field whose
    name shares words with the control's id, and the label's words reaching a UI
    string the app draws. Both routes fail on the same kind of row, and for a
    reason that is not the app's:

      Notepad++ names its ids in a style that shares no letters with our fields.
      IDC_CHECK_ENABLTAGSMATCHHILITE carries an extra "s" (TAGS, not TAG), so
      "tagmatchhilite" is not inside it. IDC_CHECK_LINENUMBERMARGE is a typo in
      upstream - MARGE, not MARGIN - so "linenumbermargin" is not inside it.

      Some labels are one generic word - "Enable", "Default", "Display" - and
      carry no words at all to join.

    This file is the third route: a name written by hand, from reading the .rc
    block and the app's setting side by side. It is checked, not trusted. Every
    alias must name a field that exists in settings.rs, and the verifier refuses
    the row when it does not, so a stale or invented alias costs the row its
    grade rather than buying a pass.
#>
$aliases = [ordered]@{
  # Margins / border edge
  'IDC_CHECK_LINENUMBERMARGE'      = 'line_number_margin'
  'IDC_CHECK_CHANGHISTORYINDICATOR' = 'change_history_in_text'
  # Highlighting
  'IDC_CHECK_ENABLTAGSMATCHHILITE' = 'tag_match_hilite'
  'IDC_CHECK_ENABLTAGATTRHILITE'   = 'highlight_tag_attributes'
  # Editing
  'IDC_CHECK_DISABLEADVANCEDSCROLL' = 'scrollbar_advanced'
  'IDC_RADIO_LWDEF'                 = 'line_wrap_mode'
  'IDC_RADIO_LWALIGN'               = 'line_wrap_mode'
  # New document
  'IDC_RADIO_UTF8'                  = 'default_encoding'
  'IDC_RADIO_UTF8_NO_BOM'           = 'default_encoding'
  'IDC_RADIO_UTF16BIG'              = 'default_encoding'
  'IDC_RADIO_UTF16LITTLE'           = 'default_encoding'
  # Toolbar
  'IDC_RADIO_BIGICON2'              = 'toolbar_icon_set'
  'IDC_RADIO_SMALLICON2'            = 'toolbar_icon_set'
  'IDC_RADIO_DEFAULTCOLOR'          = 'toolbar_icon_colour'
  'IDC_RADIO_RED'                   = 'toolbar_icon_colour'
  'IDC_RADIO_BLUE'                  = 'toolbar_icon_colour'
  'IDC_RADIO_CYAN'                  = 'toolbar_icon_colour'
  'IDC_RADIO_GREEN'                 = 'toolbar_icon_colour'
  'IDC_RADIO_OLIVE'                 = 'toolbar_icon_colour'
  'IDC_RADIO_PURPLE'                = 'toolbar_icon_colour'
  'IDC_RADIO_YELLOW'                = 'toolbar_icon_colour'
  'IDC_RADIO_ACCENTCOLOR'           = 'toolbar_accent_colour'
  'IDC_RADIO_PARTIAL'               = 'toolbar_icon_partial'
  # Search engine
  'IDC_SEARCHENGINE_GOOGLE_RADIO'     = 'search_engine'
  'IDC_SEARCHENGINE_DUCKDUCKGO_RADIO' = 'search_engine'
  'IDC_SEARCHENGINE_YAHOO_RADIO'      = 'search_engine'
  # Print
  'IDC_BUTTON_ADDVAR'               = 'print_header_left'
  'IDC_EDIT_MT'                     = 'print_margin_top'
  'IDC_CHECK_FBOLD'                 = 'print_header_bold'
  'IDC_EDIT_VIEWPANEL'              = 'print_header_left'
  # Multi-instance: the date-time preview box
  'IDC_DATETIMEFORMAT_EDIT'         = 'datetime_format'
  # Delimiter
  'IDC_RADIO_WORDCHAR_CUSTOM'       = 'word_chars_custom'
  'IDC_RADIO_WORDCHAR_DEFAULT'      = 'word_char_list_custom'
  # Tab bar
  'IDC_CHECK_TAB_HIDE'              = 'hide_tab_bar'
  'IDC_CHECK_DRAWINACTIVE'          = 'inactive_tab_colour'
  'IDC_CHECK_SHOWONLYPINNEDBUTTON'  = 'show_only_pinned_button'
  # General
  'IDC_CHECK_HIDESTATUSBAR'         = 'hide_status_bar'
  'IDC_CHECK_HIDEMENUBAR'           = 'hide_menu_bar'
  # Cloud link
  'IDC_CHECK_CLICKABLELINK_ENABLE'  = 'clickable_link'
  'IDC_CHECK_CLICKABLELINK_FULLBOXMODE' = 'clickable_link_fullbox'
  'IDC_NOCLOUD_RADIO'               = 'cloud_mode'
  'IDC_WITHCLOUD_RADIO'             = 'cloud_mode'
  'IDC_URISCHEMES_EDIT'             = 'uri_schemes'
  # Misc
  'IDC_CHECK_ENABLEDOCSWITCHER'     = 'doc_switcher'
  'IDC_CHECK_ENABLEDOCPEEKER'       = 'doc_peeker'
  'IDC_CHECK_ENABLEDOCPEEKONMAP'    = 'peek_on_document_map'
  'IDC_CHECK_STYLEMRU'              = 'style_mru'
  'IDC_CHECK_MUTE_SOUNDS'           = 'mute_sounds'
  'IDC_CHECK_SHORTTITLE'            = 'short_title'
  'IDC_CHECK_DETECTENCODING'        = 'autodetect_encoding'
  'IDC_CHECK_SAVEALLCONFIRM'        = 'save_all_confirm'
  'IDC_CHECK_UPDATEGOTOEOF'         = 'scroll_to_last_after_update'
  'IDC_CHECK_UPDATESILENTLY'        = 'update_silently'
  'IDC_COMBO_AUTOUPDATE'            = 'auto_update_choice'
  'IDC_COMBO_SC_TECHNOLOGY_CHOICE'  = 'tray_action'
  'IDC_EDIT_WORKSPACEFILEEXT'       = 'auto_update_choice'
  'IDC_CHECK_ALOOWSIMLINKFAW'       = 'symlinks_in_faw'
  # Performance
  'IDC_CHECK_PERFORMANCE_ALLOWAUTOCOMPLETION' = 'allow_auto_completion'
  'IDC_CHECK_PERFORMANCE_ALLOWBRACEMATCH'     = 'allow_brace_match'
  'IDC_CHECK_PERFORMANCE_ENABLE'              = 'large_file_restriction'
  'IDC_EDIT_PERFORMANCE_FILESIZE'             = 'large_file_size_mb'
  # Recent files
  'IDC_EDIT_MAXNBFILEVAL'           = 'recent_max_entries'
  'IDC_RADIO_CUSTOMIZELENTH'        = 'recent_customize_length'
  'IDC_CHECK_INSUBMENU'             = 'recent_in_submenu'
  # Searching
  'IDC_CHECK_FILL_DIR_FIELD_FROM_ACTIVE_DOC' = 'fill_find_dir_from_doc'
  'IDC_INSELECTION_THRESHOLD_EDIT'  = 'inselection_threshold'
  # Default directory
  'IDC_OPENSAVEDIR_FOLLOWCURRENT_RADIO'   = 'open_save_follow_current'
  'IDC_OPENSAVEDIR_REMEMBERLAST_RADIO'    = 'remember_last_dir'
  'IDC_OPENSAVEDIR_CHECK_DROPFOLDEROPENFILES' = 'drop_folder_as_files'
  # Auto-completion's matched pairs
  'IDC_MACHEDPAIROPEN_EDIT1'        = 'matched_pair_open'
  'IDC_MACHEDPAIROPEN_EDIT2'        = 'matched_pair_open'
  'IDC_MACHEDPAIROPEN_EDIT3'        = 'matched_pair_open'
  'IDC_MACHEDPAIRCLOSE_EDIT1'       = 'matched_pair_close'
  'IDC_MACHEDPAIRCLOSE_EDIT2'       = 'matched_pair_close'
  'IDC_MACHEDPAIRCLOSE_EDIT3'       = 'matched_pair_close'
  # Editing-2
  'IDC_CHECK_NPC_COLOR'             = 'npc_custom_colour'
  'IDC_CHECK_WITHCUSTOMCOLOR_CRLF'  = 'npc_custom_colour'
  'IDC_RADIO_NPC_ABBREVIATION'      = 'npc_appearance'
  'IDC_RADIO_NPC_CODEPOINT'         = 'npc_appearance'
  'IDC_RADIO_PLAINTEXT_CRLF'        = 'npc_appearance'
  'IDC_RADIO_ROUNDCORNER_CRLF'      = 'round_corner'
  'IDC_CHECK_MULTISELECTION'        = 'multi_editing'
  # Indentation
  'IDC_RADIO_USINGTAB'              = 'indent_using_tab'
  'IDC_RADIO_REPLACEBYSPACE'        = 'indent_using_tab'
  'IDC_EDIT_TABSIZEVAL'             = 'tab_width'
  'IDC_CHECK_BACKSPACEUNINDENT'     = 'backspace_unindent'
  'IDC_CHECK_DEFAULTTABVALUE'       = 'default_tab_value'
  'IDC_RADIO_AUTOINDENT_ADVANCED'   = 'auto_indent_mode'
  'IDC_RADIO_AUTOINDENT_BASIC'      = 'auto_indent_mode'
  # Margins
  'IDC_RADIO_CONSTANT'              = 'line_number_width'
  'IDC_RADIO_DYNAMIC'               = 'line_number_width_dynamic'
  'IDC_RADIO_BOX'                   = 'fold_margin_style'
  'IDC_RADIO_CIRCLE'                = 'fold_margin_style'
  'IDC_CHECK_BOOKMARKMARGE'         = 'show_bookmark_margin'
  # Language
  'IDC_CHECK_BACKSLASHISESCAPECHARACTERFORSQL' = 'backslash_is_escape_sql'
  'IDC_CHECK_LANGMENUCOMPACT'       = 'lang_menu_compact'
  # Dark mode
  'IDC_RADIO_DARKMODE_BLACK'        = 'theme'
  'IDC_RADIO_DARKMODE_LIGHTMODE'    = 'theme'
  'IDC_RADIO_DARKMODE_CUSTOMIZED'   = 'darkmode_swatch'
  'IDC_RADIO_DARKMODE_BLUE'         = 'darkmode_swatch'
  'IDC_RADIO_DARKMODE_CYAN'         = 'darkmode_swatch'
  'IDC_RADIO_DARKMODE_GREEN'        = 'darkmode_swatch'
  'IDC_RADIO_DARKMODE_OLIVE'        = 'darkmode_swatch'
  'IDC_RADIO_DARKMODE_PURPLE'       = 'darkmode_swatch'
  'IDC_RADIO_DARKMODE_RED'          = 'darkmode_swatch'
  # New document
  'IDC_CHECK_ADDNEWDOCONSTARTUP'    = 'new_doc_on_startup'
  'IDC_CHECK_OPENANSIASUTF8'        = 'ansi_as_utf8'
  'IDC_CHECK_USEFIRSTLINEASUNTITLE' = 'first_line_as_tab_name'
  # Backup
  'IDC_RADIO_BKNONE'                = 'backup_on_save'
  'IDC_RADIO_BKSIMPLE'              = 'backup_on_save'
  'IDC_RADIO_BKVERBOSE'             = 'backup_on_save'
  'IDC_BACKUPDIR_CHECK'             = 'backup_dir_custom'
  'IDC_CHECK_REMEMBERSESSION'       = 'restore_session'
  'IDC_BACKUPDIR_RESTORESESSION_CHECK' = 'snapshot_enabled'
  'IDC_CHECK_KEEPABSENTFILESINSESSION' = 'keep_absent_files'
  'IDC_BACKUPDIR_RESTORESESSION_EDIT'  = 'snapshot_secs'
  # General
  'IDC_COMBO_DIALOG_FONT_NAME'      = 'dialog_font_name'
  'IDC_COMBO_DIALOG_FONT_SIZE'      = 'dialog_font_size'
  # Multi-instance panels
  'IDC_CHECK_PLUGINPANEL'           = 'plugin_panels_visible'
  'IDC_CHECK_PROJECTPANEL'          = 'project_panels_visible'
  # Editing
  'IDC_CARETBLINKRATE_SLIDER'       = 'caret_blink_rate'
  'IDC_CHECK_SCROLLBEYONDLASTLINE'  = 'scroll_beyond_last_line'
  'IDC_CHECK_SELECTEDTEXTSINGLECOLOR' = 'selected_text_single_colour'
  'IDC_CHECK_LINECUTCOPYWITHOUTSELECTION' = 'line_cut_copy_without_selection'
  'IDC_CHECK_FOLDINGTOGGLE'         = 'folding_toggle'
  'IDC_CHECK_DISABLESELECTEDTEXTDRAGDROP' = 'selected_text_drag_drop'
  'IDC_RADIO_CLM_NONE'              = 'highlight_current_line'
  'IDC_RADIO_CLM_HILITE'            = 'highlight_current_line'
  'IDC_RADIO_CLM_FRAME'             = 'current_line_frame'
  # Tab bar
  'IDC_CHECK_ENABLETABPIN'          = 'tab_pin'
  'IDC_CHECK_LOCK'                  = 'tab_lock'
  'IDC_CHECK_REDUCE'                = 'tab_reduce'
  'IDC_CHECK_TAB_ALTICONS'          = 'tab_alt_icons'
  'IDC_CHECK_INACTTABDRAWBUTTON'    = 'inactive_tab_buttons'
  'IDC_CHECK_TAB_LAST_EXIT'         = 'exit_on_last_tab'
  'IDC_CHECK_HIDE'                  = 'hide_toolbar'
  # Searching
  'IDC_CHECK_FINDDLG_ALWAYS_VISIBLE' = 'find_dialog_always_visible'
  'IDC_CHECK_MONOSPACEDFONT_FINDDLG' = 'monospaced_font_find_dlg'
  'IDC_CHECK_SHOWONCEPERFOUNDLINE'  = 'show_once_per_found_line'
  'IDC_CHECK_FIF_IGNOREOPENEDFILES' = 'fif_prefer_disk'
  # Highlighting
  'IDC_CHECK_ENABLSMARTHILITE'      = 'smart_hilite'
  'IDC_CHECK_HIGHLITENONEHTMLZONE'  = 'highlight_html_zone'
  'IDC_CHECK_SMARTHILITEANOTHERRVIEW' = 'smart_hilite_another_view'
  'IDC_CHECK_MARKALLCASESENSITIVE'  = 'mark_all_match_case'
  'IDC_CHECK_MARKALLWHOLEWORDONLY'  = 'mark_all_whole_word'
  # Recent files
  'IDC_CHECK_DONT_CHECK_AT_LAUNCH'  = 'recent_check_at_launch'
  # Print
  'IDC_CHECK_INVERT'                = 'print_invert'
}
$aliases
